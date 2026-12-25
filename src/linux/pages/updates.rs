//! System updates through PackageKit, apps through `flatpak`, drivers through
//! `ubuntu-drivers` and a read-only look at firmware.
//!
//! What runs is kept in a static, so closing the page never stops it and
//! opening the page again shows it.
use crate::{
    control,
    packages::{
        Change, ChangeKind, Event, Failure, NO_FILTER, ONLY_TRUSTED, PATH, SERVICE, SIMULATE,
        WAITING_FOR_LOCK, change, install_with, parts, tool_failure, transaction,
    },
};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    process::{Command, Stdio},
    sync::{Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};

#[path = "updates/flatpak.rs"]
mod flatpak;
#[path = "updates/hardware.rs"]
mod hardware;
#[path = "updates/manager.rs"]
mod manager;
pub use flatpak::{App, apps, update_apps};
pub use hardware::{
    Device, Firmware, drivers, firmware, install_driver, prepare_driver, prepare_removal,
    remove_drivers,
};
pub use manager::{
    ADD_ONS, APPS, Options, QUIET, SECURITY_ONLY, open_sources, options, set_automatic,
    set_check_every, set_flag, set_remove_old, set_skipped, valid_entry,
};

const REFRESH_ROLE: u32 = 13;

const APT_GET: &str = "/usr/bin/apt-get";
const MINT: &str = "com.linuxmint.updates";
const SKIPPED: &str = "blacklisted-packages";
const SKIP_FILE: &str = "/etc/mintupdate.blacklist";
const AUTOMATION: &str = "/usr/bin/mintupdate-automation";
/// Turns automatic installs on and hands over what they must skip, under one
/// password. The list arrives on standard input.
const AUTOMATIC_ON: &str = "/usr/bin/mintupdate-automation upgrade enable && exec /usr/bin/mintupdate-automation blacklist enable";
const HISTORY: &str = "/var/log/apt/history.log";
const SOURCES: &str = "/usr/bin/mintsources";
const READ_LIMIT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Update {
    pub id: String,
    pub name: String,
    pub version: String,
    pub arch: String,
    pub summary: String,
    pub security: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listing {
    /// Security updates first.
    pub ready: Vec<Update>,
    /// Held back by the system. Never installed from here.
    pub held: Vec<Update>,
    /// The person chose to skip these in the update manager.
    pub ignored: Vec<Update>,
    pub checked: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Restart {
    Session,
    Computer,
}

/// The card that shows what runs and how it ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Updates,
    Apps,
    Drivers,
}

/// What a confirmation is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Updates,
    /// The packages of a driver, as they go to `apt-get`.
    Driver(Vec<String>),
    /// Taking the added drivers of a device away. `own` says whether the system
    /// has one that takes over.
    NoDriver {
        own: bool,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    #[default]
    Idle,
    Reading,
    Checking,
    Preparing,
    /// Waits for the person, because more than updates would happen.
    Confirm(Target, Vec<Change>),
    Installing {
        percent: Option<u8>,
        item: String,
        waiting: bool,
    },
    UpdatingApps,
    InstallingDriver,
}

impl Activity {
    /// Nothing is running, so something new may start.
    pub fn free(&self) -> bool {
        matches!(self, Self::Idle | Self::Confirm(..))
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub activity: Activity,
    pub place: Place,
    /// `Err` when there is no update service here.
    pub listing: Option<Result<Listing, String>>,
    pub failure: Option<Failure>,
    pub done: Option<&'static str>,
    pub restart: Option<Restart>,
    /// Counts finished work, so the page knows to read its other lists again.
    pub finished: u32,
    read_at: Option<Instant>,
}

static STATE: Mutex<State> = Mutex::new(State {
    activity: Activity::Idle,
    place: Place::Updates,
    listing: None,
    failure: None,
    done: None,
    restart: None,
    finished: 0,
    read_at: None,
});

fn shared() -> MutexGuard<'static, State> {
    // A panic in a worker must not take the page with it.
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn state() -> State {
    let mut state = shared().clone();
    if Path::new("/var/run/reboot-required").exists() {
        state.restart = Some(Restart::Computer);
    }
    state
}

fn set_activity(activity: Activity) {
    shared().activity = activity;
}

/// Starts `work` unless something else runs. What it returns is the outcome.
fn start(
    place: Place,
    first: Activity,
    work: impl FnOnce() -> Result<Outcome, Failure> + Send + 'static,
) -> bool {
    {
        let mut state = shared();
        if !state.activity.free() {
            return false;
        }
        state.activity = first;
        state.place = place;
        state.failure = None;
        state.done = None;
    }
    thread::spawn(move || {
        // Ends in `Idle` even if the work panics, so the page stays usable.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
            .unwrap_or_else(|_| Err("Something went wrong here. Try again.".to_owned().into()));
        let asks = matches!(outcome, Ok(Outcome::Ask(..)));
        // Show what is really there now, whatever happened.
        let listing = (!asks).then(read_listing);
        let mut state = shared();
        state.activity = Activity::Idle;
        match outcome {
            Ok(Outcome::Ask(target, changes)) => {
                state.activity = Activity::Confirm(target, changes);
            }
            Ok(Outcome::Done(text)) => state.done = text,
            Err(failure) => state.failure = Some(failure),
        }
        if let Some(listing) = listing {
            // A list that could not be read again must not hide the one shown.
            if listing.is_ok() || state.failure.is_none() || state.listing.is_none() {
                state.listing = Some(listing);
            }
            state.read_at = Some(Instant::now());
            state.finished += 1;
        }
    });
    true
}

enum Outcome {
    Done(Option<&'static str>),
    Ask(Target, Vec<Change>),
}

/// Reads the list again when it has not been read lately.
pub fn load(older_than: Duration) {
    let stale = shared().read_at.is_none_or(|at| at.elapsed() >= older_than);
    if stale && shared().activity == Activity::Idle {
        start(Place::Updates, Activity::Reading, || {
            Ok(Outcome::Done(None))
        });
    }
}

pub fn check() {
    start(Place::Updates, Activity::Checking, || {
        transaction("RefreshCache", &(false,), |_| {})?;
        Ok(Outcome::Done(None))
    });
}

/// Installs every ready update. `approved` is what the person already agreed
/// would happen besides the updates themselves.
pub fn install_updates(approved: Vec<Change>) {
    start(Place::Updates, Activity::Preparing, move || {
        let listing = read_listing().map_err(Failure::Other)?;
        if listing.ready.is_empty() {
            return Ok(Outcome::Done(None));
        }
        let ids: Vec<String> = listing.ready.iter().map(|u| u.id.clone()).collect();

        let mut changes = Vec::new();
        transaction(
            "UpdatePackages",
            &(ONLY_TRUSTED | SIMULATE, &ids),
            |event| {
                if let Event::Package(info, id, _) = event {
                    changes.extend(change(info, &id));
                }
            },
        )?;
        let extras = extras(&changes, &listing)?;
        if !extras.iter().all(|extra| approved.contains(extra)) {
            return Ok(Outcome::Ask(Target::Updates, extras));
        }

        let installing = |percent, item, waiting| Activity::Installing {
            percent,
            item,
            waiting,
        };
        let (mut percent, mut item, mut waiting) = (None, String::new(), false);
        set_activity(installing(percent, item.clone(), waiting));
        transaction("UpdatePackages", &(ONLY_TRUSTED, &ids), |event| {
            match event {
                Event::Percentage(value) => {
                    percent = u8::try_from(value).ok().filter(|p| *p <= 100)
                }
                Event::Status(status) => waiting = status == WAITING_FOR_LOCK,
                Event::Item(id) | Event::Package(_, id, _) => {
                    item = id.split(';').next().unwrap_or_default().to_owned();
                }
                Event::Restart(kind) => {
                    let mut state = shared();
                    state.restart = state.restart.max(restart(kind));
                    return;
                }
            }
            set_activity(installing(percent, item.clone(), waiting));
        })?;
        Ok(Outcome::Done(Some("The updates were installed.")))
    });
}

pub fn cancel_confirm() {
    let mut state = shared();
    if matches!(state.activity, Activity::Confirm(..)) {
        state.activity = Activity::Idle;
    }
}

/// What would happen besides updating the chosen packages. An error when the
/// plan must not run at all.
fn extras(changes: &[Change], listing: &Listing) -> Result<Vec<Change>, Failure> {
    let asked: HashSet<_> = listing.ready.iter().map(|u| (&u.name, &u.arch)).collect();
    let kept: HashSet<_> = listing
        .held
        .iter()
        .chain(&listing.ignored)
        .map(|u| (&u.name, &u.arch))
        .collect();
    let mut extras = Vec::new();
    for change in changes {
        let key = (&change.name, &change.arch);
        if kept.contains(&key) {
            return Err(Failure::Other(format!(
                "Nothing was installed. This would also change {}, which is held back.",
                change.name
            )));
        }
        if !(change.kind == ChangeKind::Update && asked.contains(&key)) {
            extras.push(change.clone());
        }
    }
    Ok(extras)
}

fn restart(kind: u32) -> Option<Restart> {
    match kind {
        3 | 5 => Some(Restart::Session),
        4 | 6 => Some(Restart::Computer),
        _ => None,
    }
}

/// Sorts what the service reports into what may be installed and what may not.
/// `sources` maps a package and architecture to its source package, which is
/// what the update manager's ignore list names.
fn listing(
    found: Vec<(u32, String, String)>,
    ignore: &[String],
    sources: &HashMap<(String, String), String>,
) -> Listing {
    let mut listing = Listing::default();
    for (info, id, summary) in found {
        let info = info & 0xffff;
        let (name, version, arch) = parts(&id);
        let source = sources
            .get(&(name.clone(), arch.clone()))
            .unwrap_or(&name)
            .clone();
        let update = Update {
            id,
            name,
            version,
            arch,
            summary,
            // Security, or critical.
            security: info == 8 || info == 26,
        };
        if is_ignored(ignore, &source, &update.version) {
            listing.ignored.push(update);
        } else if info == 9 {
            listing.held.push(update);
        } else {
            listing.ready.push(update);
        }
    }
    listing
        .ready
        .sort_by(|a, b| (!a.security, &a.name).cmp(&(!b.security, &b.name)));
    listing
}

/// The update manager's rule: a source package pattern, or `pattern=version`.
fn is_ignored(ignore: &[String], source: &str, version: &str) -> bool {
    ignore.iter().any(|entry| {
        let (pattern, wanted) = entry
            .split_once('=')
            .map_or((entry.as_str(), ""), |(a, b)| (a, b));
        matches(pattern.as_bytes(), source.as_bytes()) && (wanted.is_empty() || wanted == version)
    })
}

/// File name patterns as the update manager reads them: `*`, `?` and `[...]`.
fn matches(pattern: &[u8], text: &[u8]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => (0..=text.len()).any(|at| matches(rest, &text[at..])),
        Some((b'[', rest)) if let Some(end) = rest.iter().position(|b| *b == b']') => {
            let (mut set, after) = (&rest[..end], &rest[end + 1..]);
            let not = set.first() == Some(&b'!');
            if not {
                set = &set[1..];
            }
            let Some((first, text)) = text.split_first() else {
                return false;
            };
            let mut inside = false;
            while let Some((low, more)) = set.split_first() {
                if let [b'-', high, more @ ..] = more {
                    inside |= (*low..=*high).contains(first);
                    set = more;
                } else {
                    inside |= low == first;
                    set = more;
                }
            }
            inside != not && matches(after, text)
        }
        Some((expected, rest)) => text.split_first().is_some_and(|(first, text)| {
            (*expected == b'?' || expected == first) && matches(rest, text)
        }),
    }
}

/// Both places the update manager keeps what to skip.
fn ignore_list() -> Vec<String> {
    let mut list = skipped().unwrap_or_default();
    list.extend(file_entries(
        &std::fs::read_to_string(SKIP_FILE).unwrap_or_default(),
    ));
    list
}

/// The person's own list. `None` where there is no update manager.
fn skipped() -> Option<Vec<String>> {
    if !control::has_key(MINT, SKIPPED) {
        return None;
    }
    control::get(MINT, SKIPPED)
        .ok()
        .map(|value| control::strings(&value))
}

fn file_entries(text: &str) -> impl Iterator<Item = String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
}

fn source_names() -> Result<HashMap<(String, String), String>, String> {
    let format = "-f=${Package}\t${Architecture}\t${source:Package}\n";
    let printed = control::run("dpkg-query", &["-W", format], READ_LIMIT)?;
    Ok(printed
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            let key = (columns.next()?.to_owned(), columns.next()?.to_owned());
            Some((key, columns.next()?.to_owned()))
        })
        .collect())
}

fn read_listing() -> Result<Listing, String> {
    let mut found = Vec::new();
    transaction("GetUpdates", &(NO_FILTER,), |event| {
        if let Event::Package(info, id, summary) = event {
            found.push((info, id, summary));
        }
    })
    .map_err(|failure| match failure {
        Failure::Busy => "Another program is installing software.".to_owned(),
        Failure::Other(text) => text,
    })?;
    let ignore = ignore_list();
    // Without source names an ignored package could slip through.
    let sources = match source_names() {
        Err(_) if !ignore.is_empty() => {
            return Err("The list of skipped updates could not be checked.".into());
        }
        sources => sources.unwrap_or_default(),
    };
    let mut listing = listing(found, &ignore, &sources);
    listing.checked = since_refresh();
    Ok(listing)
}

/// `None` when the lists were never refreshed, or the service cannot say.
fn since_refresh() -> Option<Duration> {
    let seconds: u32 = control::system_bus()
        .ok()?
        .call_method(
            Some(SERVICE),
            PATH,
            Some(SERVICE),
            "GetTimeSinceAction",
            &(REFRESH_ROLE,),
        )
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    (seconds != u32::MAX).then(|| Duration::from_secs(seconds.into()))
}

#[cfg(test)]
#[path = "updates/tests.rs"]
mod tests;
#[cfg(test)]
use flatpak::*;
#[cfg(test)]
use hardware::*;
#[cfg(test)]
use manager::*;
