//! System updates through PackageKit, apps through `flatpak`, drivers through
//! `ubuntu-drivers` and a read-only look at firmware.
//!
//! What runs is kept in a static, so closing the page never stops it and
//! opening the page again shows it.
use crate::control;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    process::{Command, Stdio},
    sync::{Mutex, MutexGuard},
    thread,
    time::{Duration, Instant},
};
use zbus::{
    Message,
    blocking::{Connection, MessageIterator, fdo::DBusProxy},
    message::Type,
    zvariant::{OwnedObjectPath, OwnedValue},
};

const SERVICE: &str = "org.freedesktop.PackageKit";
const PATH: &str = "/org/freedesktop/PackageKit";
const TRANSACTION: &str = "org.freedesktop.PackageKit.Transaction";

/// PackageKit's flags are bit sets of its enum values.
const ONLY_TRUSTED: u64 = 1 << 1;
const SIMULATE: u64 = 1 << 2;
const NO_FILTER: u64 = 1 << 1;
const REFRESH_ROLE: u32 = 13;
const WAITING_FOR_LOCK: u32 = 30;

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
/// An install is never cut short.
const INSTALL_LIMIT: Duration = Duration::from_secs(12 * 3600);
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Install,
    Remove,
    Update,
    Downgrade,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub kind: ChangeKind,
    pub name: String,
    pub version: String,
    pub arch: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Another program holds the package lock.
    Busy,
    Other(String),
}

impl From<String> for Failure {
    fn from(text: String) -> Self {
        Self::Other(text)
    }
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
                "Installing these would also change {}, which is held back. Use the update manager for this.",
                change.name
            )));
        }
        if !(change.kind == ChangeKind::Update && asked.contains(&key)) {
            extras.push(change.clone());
        }
    }
    Ok(extras)
}

/// One line of a simulated run. `None` for steps that change nothing.
fn change(info: u32, id: &str) -> Option<Change> {
    let kind = match info {
        11 => ChangeKind::Update,
        12 => ChangeKind::Install,
        13 | 15 | 27 => ChangeKind::Remove,
        20 => ChangeKind::Downgrade,
        // Downloading, cleaning up, finished, preparing, decompressing.
        10 | 14 | 18 | 21 | 22 => return None,
        _ => ChangeKind::Other,
    };
    let (name, version, arch) = parts(id);
    Some(Change {
        kind,
        name,
        version,
        arch,
    })
}

/// A package id is `name;version;arch;source`.
fn parts(id: &str) -> (String, String, String) {
    let mut parts = id.split(';').map(str::to_owned);
    let mut next = || parts.next().unwrap_or_default();
    (next(), next(), next())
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

/// The strings of a list as `gsettings` prints it, such as `['a', 'b']`.
fn strings(printed: &str) -> Vec<String> {
    printed
        .split(['\'', '"'])
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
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
        .map(|value| strings(&value))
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

enum Event {
    Package(u32, String, String),
    /// The package being worked on.
    Item(String),
    Status(u32),
    Percentage(u32),
    Restart(u32),
}

/// Runs one PackageKit transaction and reports its signals until it ends.
fn transaction<B>(method: &str, body: &B, mut on: impl FnMut(Event)) -> Result<(), Failure>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let lost = || Failure::Other("The update service stopped answering.".into());
    let absent = |_| Failure::Other("This system has no update service this page can use.".into());
    let bus = control::asking_bus().map_err(absent)?;
    let path: OwnedObjectPath = bus
        .call_method(Some(SERVICE), PATH, Some(SERVICE), "CreateTransaction", &())
        .and_then(|reply| reply.body().deserialize())
        .map_err(absent)?;
    let messages = listen(&bus, path.as_str()).map_err(|_| lost())?;
    // Lets the system ask for a password, and keeps summaries readable.
    let locale = std::env::var("LANG").unwrap_or_else(|_| "en_US.UTF-8".into());
    let hints = [
        "interactive=true".to_owned(),
        "background=false".to_owned(),
        format!("locale={locale}"),
    ];
    let call = Message::method_call(path.as_str(), method)
        .and_then(|call| call.destination(SERVICE))
        .and_then(|call| call.interface(TRANSACTION))
        .and_then(|call| call.build(body))
        .map_err(|_| lost())?;
    let serial = call.primary_header().serial_num();
    bus.call_method(
        Some(SERVICE),
        path.as_str(),
        Some(TRANSACTION),
        "SetHints",
        &(&hints[..],),
    )
    .map_err(|_| lost())?;
    // The reply arrives among the signals, so nothing waits with a full queue.
    bus.send(&call).map_err(|_| lost())?;

    let mut error = None;
    for message in messages {
        let message = message.map_err(|_| lost())?;
        let header = message.header();
        if header.message_type() == Type::Error && header.reply_serial() == Some(serial) {
            return Err(refused(&zbus::Error::from(message.clone())));
        }
        if header.message_type() != Type::Signal {
            continue;
        }
        let member = header.member().map_or("", |m| m.as_str());
        let body = message.body();
        if member == "NameOwnerChanged" {
            if let Ok((name, old, _)) = body.deserialize::<(String, String, String)>()
                && name == SERVICE
                && !old.is_empty()
            {
                return Err(lost());
            }
            continue;
        }
        if header.path().is_none_or(|p| p.as_str() != path.as_str()) {
            continue;
        }
        match member {
            "Package" => {
                if let Ok((info, id, summary)) = body.deserialize::<(u32, String, String)>() {
                    on(Event::Package(info & 0xffff, id, summary));
                }
            }
            "ItemProgress" => {
                if let Ok((id, _, _)) = body.deserialize::<(String, u32, u32)>() {
                    on(Event::Item(id));
                }
            }
            "PropertiesChanged" => {
                type Changed = (String, HashMap<String, OwnedValue>, Vec<String>);
                if let Ok((_, values, _)) = body.deserialize::<Changed>() {
                    let number = |name: &str| values.get(name)?.downcast_ref::<u32>().ok();
                    if let Some(status) = number("Status") {
                        on(Event::Status(status));
                    }
                    if let Some(percent) = number("Percentage") {
                        on(Event::Percentage(percent));
                    }
                }
            }
            "RequireRestart" => {
                if let Ok((kind, _)) = body.deserialize::<(u32, String)>() {
                    on(Event::Restart(kind));
                }
            }
            "ErrorCode" => {
                if let Ok((code, details)) = body.deserialize::<(u32, String)>() {
                    error = Some(reason(code, &details));
                }
            }
            "EulaRequired" | "MediaChangeRequired" | "RepoSignatureRequired" => {
                error = Some(Failure::Other(
                    "An update needs an answer this page cannot give. Use the update manager."
                        .into(),
                ));
            }
            "Finished" => {
                let (exit, _): (u32, u32) = body.deserialize().map_err(|_| lost())?;
                return match exit {
                    1 => Ok(()),
                    // Needs untrusted packages, which are never installed.
                    8 => Err(Failure::Other(
                        "An update is not signed by its source, so it was not installed.".into(),
                    )),
                    _ => {
                        Err(error
                            .unwrap_or_else(|| Failure::Other("The work did not finish.".into())))
                    }
                };
            }
            "Destroy" => return Err(error.unwrap_or_else(lost)),
            _ => {}
        }
    }
    Err(lost())
}

/// Subscribes before the work is asked for, so no signal is missed.
fn listen(bus: &Connection, path: &str) -> zbus::Result<MessageIterator> {
    let daemon = DBusProxy::new(bus)?;
    let rules = [
        format!("type='signal',path='{path}'"),
        format!(
            "type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged',arg0='{SERVICE}'"
        ),
    ];
    for rule in &rules {
        daemon.add_match_rule(rule.as_str().try_into()?)?;
    }
    Ok(MessageIterator::from(bus))
}

fn reason(code: u32, details: &str) -> Failure {
    let text = match code {
        // Could not get the lock, or needs it.
        26 | 67 => return Failure::Busy,
        2 => "There is no network connection.",
        5 | 30 | 31 => "A software source could not be verified, so nothing was installed from it.",
        46 => "There is not enough free space.",
        48 => "Nothing changed, because the system did not get permission.",
        _ => details
            .lines()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("The update service gave no reason."),
    };
    Failure::Other(text.to_owned())
}

fn refused(error: &zbus::Error) -> Failure {
    Failure::Other(match error {
        zbus::Error::MethodError(name, _, _) if name.contains("RefusedByPolicy") => {
            "Nothing changed, because the system did not get permission.".to_owned()
        }
        error => control::refused(error),
    })
}

/// Runs a tool that installs. Its output goes nowhere that can close, so the
/// install survives this program.
fn install_with(program: &str, arguments: &[&str]) -> Result<(), Failure> {
    // The person's own folder where there is one, and never a file already there.
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, Into::into);
    let errors = folder.join(format!("install-{}.log", std::process::id()));
    let _ = std::fs::remove_file(&errors);
    let log = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&errors)
        .map_err(|error| Failure::Other(format!("Could not start. {error}")))?;
    let status = Command::new(program)
        .args(arguments)
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .status();
    let text = std::fs::read_to_string(&errors).unwrap_or_default();
    let _ = std::fs::remove_file(&errors);
    let status = status.map_err(|error| Failure::Other(format!("Could not start. {error}")))?;
    if status.success() {
        return Ok(());
    }
    if program == "pkexec" && matches!(status.code(), Some(126 | 127)) {
        return Err(Failure::Other(
            "Nothing changed, because the system did not get permission.".into(),
        ));
    }
    Err(tool_failure(&text))
}

fn tool_failure(errors: &str) -> Failure {
    if errors.contains("Could not get lock") || errors.contains("Unable to acquire the dpkg") {
        return Failure::Busy;
    }
    let line = errors
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("It gave no reason.");
    Failure::Other(line.trim_start_matches("E: ").to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub name: String,
    pub id: String,
    pub version: String,
    /// What `flatpak update` takes.
    pub reference: String,
    /// Installed for one person only.
    pub own: bool,
}

/// `None` when this system has no Flatpak.
pub fn apps() -> Option<Result<Vec<App>, String>> {
    let mut apps = Vec::new();
    for (flag, own) in [("--system", false), ("--user", true)] {
        let columns = "--columns=name,application,version,ref";
        match control::run(
            "flatpak",
            &["remote-ls", flag, "--updates", columns],
            READ_LIMIT,
        ) {
            Ok(printed) => apps.extend(parse_apps(&printed, own)),
            Err(error) if error == "flatpak is not installed." => return None,
            Err(_) => return Some(Err("The app updates could not be read.".into())),
        }
    }
    let ignore = ignore_list();
    apps.retain(|app| !app_ignored(app, &ignore));
    Some(Ok(apps))
}

fn parse_apps(printed: &str, own: bool) -> Vec<App> {
    printed
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t').map(str::trim);
            let (name, id) = (columns.next()?, columns.next()?);
            let (version, reference) = (columns.next()?, columns.next()?);
            safe_reference(reference).then(|| App {
                name: if name.is_empty() { id } else { name }.to_owned(),
                id: id.to_owned(),
                version: version.to_owned(),
                reference: reference.to_owned(),
                own,
            })
        })
        .collect()
}

fn safe_reference(reference: &str) -> bool {
    reference.contains('/')
        && !reference.starts_with('-')
        && reference
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
}

fn app_ignored(app: &App, ignore: &[String]) -> bool {
    let bare = |reference: &str| {
        reference
            .trim_start_matches("app/")
            .trim_start_matches("runtime/")
            .to_owned()
    };
    ignore
        .iter()
        .any(|entry| *entry == app.id || bare(entry) == bare(&app.reference))
}

/// Updates exactly the listed apps, so skipped ones stay as they are.
pub fn update_apps(apps: Vec<App>) {
    start(Place::Apps, Activity::UpdatingApps, move || {
        for own in [false, true] {
            let references: Vec<&str> = apps
                .iter()
                .filter(|app| app.own == own)
                .map(|app| app.reference.as_str())
                .collect();
            if references.is_empty() {
                continue;
            }
            let flag = if own { "--user" } else { "--system" };
            let mut arguments = vec!["update", flag, "--noninteractive", "--"];
            arguments.extend(references);
            install_with("flatpak", &arguments)?;
        }
        Ok(Outcome::Done(Some("The apps were updated.")))
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Firmware {
    pub device: String,
    pub version: String,
}

/// Devices with newer firmware. `None` when this system cannot tell.
pub fn firmware() -> Option<Vec<Firmware>> {
    let arguments = [
        "get-updates",
        "--json",
        "--no-unreported-check",
        "--no-metadata-check",
        "--no-remote-check",
        "--no-authenticate",
    ];
    // It exits with an error when there is nothing newer.
    let printed = match control::run("fwupdmgr", &arguments, READ_LIMIT) {
        Ok(text) | Err(text) => text,
    };
    parse_firmware(&printed)
}

fn parse_firmware(printed: &str) -> Option<Vec<Firmware>> {
    let value: serde_json::Value = serde_json::from_str(printed).ok()?;
    let devices = value.get("Devices")?.as_array()?;
    Some(
        devices
            .iter()
            .filter_map(|device| {
                let newest = device.get("Releases")?.as_array()?.first()?;
                Some(Firmware {
                    device: device.get("Name")?.as_str()?.to_owned(),
                    version: newest.get("Version")?.as_str()?.to_owned(),
                })
            })
            .collect(),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Driver {
    pub package: String,
    pub free: bool,
    pub recommended: bool,
    pub installed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub drivers: Vec<Driver>,
}

/// `None` when this system has no driver finder or it found nothing to offer.
pub fn drivers() -> Option<Vec<Device>> {
    let printed = control::run("ubuntu-drivers", &["devices"], READ_LIMIT).ok()?;
    let mut devices = parse_drivers(&printed);
    for driver in devices.iter_mut().flat_map(|d| &mut d.drivers) {
        let query = ["-W", "-f=${db:Status-Status}", "--", &driver.package];
        driver.installed = control::run("dpkg-query", &query, READ_LIMIT)
            .is_ok_and(|status| status == "installed");
    }
    (!devices.is_empty()).then_some(devices)
}

fn parse_drivers(printed: &str) -> Vec<Device> {
    let mut devices: Vec<Device> = Vec::new();
    for line in printed.lines() {
        if line.starts_with("== ") {
            devices.push(Device::default());
            continue;
        }
        let (Some(device), Some((key, value))) = (devices.last_mut(), line.split_once(':')) else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "model" => device.name = value.to_owned(),
            "vendor" if device.name.is_empty() => device.name = value.to_owned(),
            "driver" => {
                let Some((package, about)) = value.split_once(" - ") else {
                    continue;
                };
                let has = |word| about.split_whitespace().any(|w| w == word);
                // A built-in driver is already there and cannot be installed.
                if valid_package(package) && !has("builtin") {
                    device.drivers.push(Driver {
                        package: package.to_owned(),
                        free: has("free"),
                        recommended: has("recommended"),
                        installed: false,
                    });
                }
            }
            _ => {}
        }
    }
    devices.retain(|device| !device.drivers.is_empty());
    devices
}

/// Debian's rule for package names. Never a leading `-`, which is an option.
fn valid_package(name: &str) -> bool {
    name.len() >= 2
        && name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        // A trailing `-` or `+` means remove or install to `apt-get`.
        && !name.ends_with(['-', '+'])
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+-.".contains(&b))
}

/// The matching kernel module package, as `ubuntu-drivers list` names it.
fn modules_for(listed: &str, package: &str) -> Option<String> {
    let line = listed
        .lines()
        .find_map(|line| line.strip_prefix(package)?.strip_prefix(", ("))?;
    let modules = line
        .strip_prefix("kernel modules provided by ")?
        .strip_suffix(')')?;
    valid_package(modules).then(|| modules.to_owned())
}

/// What `apt-get -s` says it would do.
fn parse_plan(printed: &str) -> Vec<Change> {
    printed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let verb = words.next()?;
            let name = words.next()?;
            // Only an installed package has its old version next, in brackets.
            let old = words.next().is_some_and(|word| word.starts_with('['));
            let kind = match verb {
                "Inst" if old => ChangeKind::Update,
                "Inst" => ChangeKind::Install,
                "Remv" | "Purg" => ChangeKind::Remove,
                _ => return None,
            };
            let after = if verb == "Inst" { '(' } else { '[' };
            let version = line.split_once(after)?.1;
            let version = version.split([' ', ']', ')']).next()?;
            let (name, arch) = name.split_once(':').unwrap_or((name, ""));
            Some(Change {
                kind,
                name: name.to_owned(),
                version: version.to_owned(),
                arch: arch.to_owned(),
            })
        })
        .collect()
}

/// Shows what installing this driver would do, and asks.
pub fn prepare_driver(package: String) {
    start(Place::Drivers, Activity::Preparing, move || {
        if !valid_package(&package) {
            return Err("This driver has a name that cannot be used."
                .to_owned()
                .into());
        }
        let mut packages = vec![package.clone()];
        let listed = control::run("ubuntu-drivers", &["list"], READ_LIMIT).unwrap_or_default();
        packages.extend(modules_for(&listed, &package));
        let changes = driver_plan(&packages)?;
        Ok(Outcome::Ask(Target::Driver(packages), changes))
    });
}

fn driver_plan(packages: &[String]) -> Result<Vec<Change>, Failure> {
    let mut arguments = vec!["-s", "install", "--"];
    arguments.extend(packages.iter().map(String::as_str));
    let printed =
        control::run("apt-get", &arguments, READ_LIMIT).map_err(|error| tool_failure(&error))?;
    let changes = parse_plan(&printed);
    let listing = read_listing().map_err(Failure::Other)?;
    if let Some(kept) = changes.iter().find(|change| {
        listing
            .held
            .iter()
            .chain(&listing.ignored)
            .any(|u| u.name == change.name)
    }) {
        return Err(Failure::Other(format!(
            "This driver would also change {}, which is held back. Use the driver manager for this.",
            kept.name
        )));
    }
    Ok(changes)
}

/// The words for `apt-get`. Nothing is removed unless the person agreed to it.
fn driver_arguments<'a>(packages: &'a [String], agreed: &[Change]) -> Vec<&'a str> {
    let mut arguments = vec![APT_GET, "install", "--yes"];
    if !agreed
        .iter()
        .any(|change| change.kind == ChangeKind::Remove)
    {
        arguments.push("--no-remove");
    }
    arguments.push("--");
    arguments.extend(packages.iter().map(String::as_str));
    arguments
}

pub fn install_driver(packages: Vec<String>, agreed: Vec<Change>) {
    start(Place::Drivers, Activity::InstallingDriver, move || {
        if !packages.iter().all(|package| valid_package(package)) {
            return Err("This driver has a name that cannot be used."
                .to_owned()
                .into());
        }
        // The plan may have changed while the question was open.
        let now = driver_plan(&packages)?;
        if !now.iter().all(|change| agreed.contains(change)) {
            return Ok(Outcome::Ask(Target::Driver(packages), now));
        }
        install_with("pkexec", &driver_arguments(&packages, &agreed))?;
        let mut state = shared();
        state.restart = Some(Restart::Computer);
        Ok(Outcome::Done(Some("The driver was installed.")))
    });
}

/// How the update manager is set up. `None` for what this system does not have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub automatic: Option<bool>,
    pub remove_old: Option<bool>,
    pub apps: Option<bool>,
    pub add_ons: Option<bool>,
    /// Minutes between checks, or `Some(None)` for never.
    pub check_every: Option<Option<u32>>,
    pub quiet: Option<bool>,
    pub security_only: Option<bool>,
    pub skipped: Option<Vec<String>>,
    pub history: Vec<Past>,
    pub sources: bool,
}

/// A switch of the update manager, by its GSettings key.
pub const APPS: &str = "auto-update-flatpaks";
pub const ADD_ONS: &str = "auto-update-cinnamon-spices";
pub const QUIET: &str = "tracker-disable-notifications";
pub const SECURITY_ONLY: &str = "tracker-security-only";

pub fn options() -> Options {
    let flag = |key: &str| {
        if !control::has_key(MINT, key) {
            return None;
        }
        control::get(MINT, key).ok().map(|value| value == "true")
    };
    let automation = Path::new(AUTOMATION).exists();
    // The update manager marks each automation with a file.
    let marked = |name: &str| {
        automation.then(|| {
            Path::new(&format!(
                "/var/lib/linuxmint/mintupdate-automatic-{name}-enabled"
            ))
            .exists()
        })
    };
    let number = |key: &str| control::get(MINT, key).ok()?.parse::<u32>().ok();
    let check_every = flag("refresh-schedule-enabled").map(|on| {
        let part = |key| number(key).unwrap_or(0);
        on.then(|| {
            part("autorefresh-days") * 24 * 60
                + part("autorefresh-hours") * 60
                + part("autorefresh-minutes")
        })
    });
    Options {
        automatic: marked("upgrades"),
        remove_old: marked("removals"),
        apps: flag(APPS),
        add_ons: flag(ADD_ONS),
        check_every,
        quiet: flag(QUIET),
        security_only: flag(SECURITY_ONLY),
        skipped: skipped(),
        history: parse_history(&std::fs::read_to_string(HISTORY).unwrap_or_default()),
        sources: Path::new(SOURCES).exists(),
    }
}

fn save(key: &str, value: &str) -> Result<(), String> {
    control::set(MINT, key, value).map_err(|_| "This setting could not be saved.".to_owned())
}

pub fn set_flag(key: &str, on: bool) -> Result<(), String> {
    save(key, if on { "true" } else { "false" })
}

pub fn set_check_every(minutes: Option<u32>) -> Result<(), String> {
    if let Some(minutes) = minutes {
        save("autorefresh-days", &(minutes / (24 * 60)).to_string())?;
        save("autorefresh-hours", &(minutes / 60 % 24).to_string())?;
        save("autorefresh-minutes", &(minutes % 60).to_string())?;
    }
    save(
        "refresh-schedule-enabled",
        if minutes.is_some() { "true" } else { "false" },
    )
}

/// The skip list as the automatic installer reads it, one entry a line.
fn skip_lines() -> String {
    skipped()
        .unwrap_or_default()
        .iter()
        .filter(|entry| valid_entry(entry))
        .map(|entry| format!("{entry}\n"))
        .collect()
}

pub fn set_automatic(on: bool) -> Result<(), String> {
    let limit = Duration::from_secs(600);
    if on {
        control::run_with(
            "pkexec",
            &["/bin/sh", "-c", AUTOMATIC_ON],
            Some(&skip_lines()),
            limit,
        )
        .map(drop)
    } else {
        control::run_as_admin(AUTOMATION, &["upgrade", "disable"]).map(drop)
    }
}

pub fn set_remove_old(on: bool) -> Result<(), String> {
    let action = if on { "enable" } else { "disable" };
    control::run_as_admin(AUTOMATION, &["autoremove", action]).map(drop)
}

/// A package name or pattern, or `name=version`.
pub fn valid_entry(entry: &str) -> bool {
    !entry.is_empty()
        && entry.len() <= 200
        && !entry.starts_with('-')
        && entry
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+.-*?[]!=:~_@".contains(c))
}

fn printed_list(entries: &[String]) -> String {
    let entries: Vec<_> = entries
        .iter()
        .filter(|entry| valid_entry(entry))
        .map(|entry| format!("'{entry}'"))
        .collect();
    format!("[{}]", entries.join(", "))
}

pub fn set_skipped(entries: Vec<String>) -> Result<(), String> {
    save(SKIPPED, &printed_list(&entries))?;
    // Automatic installs read their own copy, which needs a password to change.
    let result = match std::fs::read_to_string(SKIP_FILE) {
        Ok(text) if file_entries(&text).ne(entries.iter().cloned()) => control::run_with(
            "pkexec",
            &[AUTOMATION, "blacklist", "enable"],
            Some(&skip_lines()),
            Duration::from_secs(600),
        )
        .map(drop),
        _ => Ok(()),
    };
    shared().read_at = None;
    result
}

pub fn open_sources() -> Result<(), String> {
    let mut child = Command::new(SOURCES)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "The program could not be opened.".to_owned())?;
    thread::spawn(move || child.wait());
    Ok(())
}

/// One past change to the installed software.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past {
    pub when: String,
    /// Such as "3 updated, 1 removed".
    pub what: String,
    pub names: String,
}

const MOST_PAST: usize = 15;

/// Reads `apt`'s own log, newest first.
fn parse_history(log: &str) -> Vec<Past> {
    let mut found: Vec<Past> = log
        .split("\n\n")
        .filter_map(|block| {
            let when = block
                .lines()
                .find_map(|line| line.strip_prefix("Start-Date: "))?;
            let (date, time) = when.split_once("  ")?;
            let (mut what, mut names) = (Vec::new(), Vec::new());
            for (key, word) in [
                ("Upgrade: ", "updated"),
                ("Install: ", "added"),
                ("Downgrade: ", "put back"),
                ("Remove: ", "removed"),
                ("Purge: ", "removed"),
            ] {
                let Some(list) = block.lines().find_map(|line| line.strip_prefix(key)) else {
                    continue;
                };
                let packages: Vec<_> = list
                    .split("), ")
                    .filter_map(|entry| entry.split([':', ' ']).next())
                    .collect();
                what.push(format!("{} {word}", packages.len()));
                names.extend(packages);
            }
            (!what.is_empty()).then(|| Past {
                when: format!("{date} {}", time.get(..5).unwrap_or(time)),
                what: what.join(", "),
                names: names.join(", "),
            })
        })
        .collect();
    found.reverse();
    found.truncate(MOST_PAST);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(info: u32, name: &str) -> (u32, String, String) {
        (info, format!("{name};2.0;amd64;main"), "About it".into())
    }

    fn sample() -> Listing {
        let sources =
            HashMap::from([(("libfoo1".to_owned(), "amd64".to_owned()), "foo".to_owned())]);
        listing(
            vec![
                found(5, "zed"),
                found(8, "openssl"),
                found(9, "held"),
                found(6, "libfoo1"),
                found(5, "app"),
            ],
            &strings("['fo*', 'zed=1.0']"),
            &sources,
        )
    }

    #[test]
    fn security_comes_first_and_skipped_or_held_stay_apart() {
        let listing = sample();
        let names = |list: &[Update]| list.iter().map(|u| u.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&listing.ready), ["openssl", "app", "zed"]);
        assert_eq!(names(&listing.held), ["held"]);
        // Skipped by its source package name.
        assert_eq!(names(&listing.ignored), ["libfoo1"]);
        assert!(listing.ready[0].security && !listing.ready[1].security);
    }

    #[test]
    fn ignore_patterns_follow_the_update_manager() {
        let list = strings("['linux-*', 'vim=9.1', 'lib[a-c]?']");
        assert!(is_ignored(&list, "linux-meta", "1"));
        assert!(is_ignored(&list, "vim", "9.1"));
        assert!(!is_ignored(&list, "vim", "9.2"));
        assert!(is_ignored(&list, "libb2", "1"));
        assert!(!is_ignored(&list, "libd2", "1"));
        assert!(!is_ignored(&list, "linux", "1"));
        assert_eq!(strings("@as []"), Vec::<String>::new());
    }

    #[test]
    fn a_plan_with_more_than_updates_is_asked_about() {
        let listing = sample();
        let plan = |lines: &[(u32, &str)]| {
            lines
                .iter()
                .filter_map(|(info, name)| change(*info, &format!("{name};2.0;amd64;x")))
                .collect::<Vec<_>>()
        };
        let only = plan(&[(11, "openssl"), (11, "app"), (10, "other"), (14, "x")]);
        assert_eq!(extras(&only, &listing), Ok(Vec::new()));
        let more = plan(&[(11, "app"), (12, "new"), (13, "old"), (11, "stranger")]);
        let kinds: Vec<_> = extras(&more, &listing)
            .unwrap()
            .into_iter()
            .map(|c| (c.kind, c.name))
            .collect();
        assert_eq!(
            kinds,
            [
                (ChangeKind::Install, "new".to_owned()),
                (ChangeKind::Remove, "old".to_owned()),
                (ChangeKind::Update, "stranger".to_owned()),
            ]
        );
        // Untrusted and unknown steps are never silent.
        assert_eq!(change(23, "a;1;amd64;x").unwrap().kind, ChangeKind::Other);
        // A held or skipped package is never touched.
        assert!(extras(&plan(&[(13, "held")]), &listing).is_err());
        assert!(extras(&plan(&[(11, "libfoo1")]), &listing).is_err());
    }

    #[test]
    fn errors_are_put_in_plain_words() {
        assert_eq!(reason(26, "E: lock"), Failure::Busy);
        assert_eq!(
            reason(13, "\nbroken\nmore"),
            Failure::Other("broken".into())
        );
        assert_eq!(
            tool_failure("E: Could not get lock /var/lib/dpkg/lock"),
            Failure::Busy
        );
        assert_eq!(
            tool_failure("x\nE: No space\n"),
            Failure::Other("No space".into())
        );
        assert_eq!(restart(4), Some(Restart::Computer));
        assert_eq!(restart(3), Some(Restart::Session));
        assert_eq!(restart(1), None);
    }

    #[test]
    fn apps_come_from_tab_separated_lines() {
        let printed = "Editor\torg.example.Editor\t2.0\tapp/org.example.Editor/x86_64/stable\n\
                       Bad\t-x\t1\t--all\n\
                       \torg.example.Platform\t\truntime/org.example.Platform/x86_64/23\n";
        let apps = parse_apps(printed, false);
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[1].name, "org.example.Platform");
        assert!(app_ignored(&apps[0], &["org.example.Editor".into()]));
        assert!(app_ignored(
            &apps[0],
            &["org.example.Editor/x86_64/stable".into()]
        ));
        assert!(!app_ignored(&apps[1], &["org.example.Editor".into()]));
    }

    #[test]
    fn drivers_are_read_with_the_recommended_one_marked() {
        let printed = "== /sys/devices/x ==\nmodalias : pci:v1\nvendor   : Maker\n\
                       model    : Graphics 3000\n\
                       driver   : nvidia-driver-535 - distro non-free recommended\n\
                       driver   : nvidia-driver-470 - distro non-free\n\
                       driver   : xserver-xorg-video-nouveau - distro free builtin\n\
                       driver   : --evil - distro free\n";
        let devices = parse_drivers(printed);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].name, "Graphics 3000");
        assert_eq!(devices[0].drivers.len(), 2);
        assert!(devices[0].drivers[0].recommended && !devices[0].drivers[0].free);
        let listed =
            "nvidia-driver-535, (kernel modules provided by linux-modules-nvidia-535-generic)\n";
        assert_eq!(
            modules_for(listed, "nvidia-driver-535").as_deref(),
            Some("linux-modules-nvidia-535-generic")
        );
        assert_eq!(modules_for(listed, "nvidia-driver-53"), None);
        assert!(!valid_package("a b"));
        assert!(!valid_package("sudo-"));
        assert!(!valid_package("-y"));
    }

    #[test]
    fn a_driver_is_installed_without_removing_unless_agreed() {
        let printed = "Reading package lists...\nInst libnew (1.0 distro [amd64])\n\
                       Inst libold:i386 [1.0] (1.1 distro [i386])\nRemv nvidia-470 [470.1]\n\
                       Conf libnew (1.0 distro [amd64])\n";
        let plan = parse_plan(printed);
        assert_eq!(plan.len(), 3);
        assert_eq!(plan[0].kind, ChangeKind::Install);
        assert_eq!(
            (plan[1].kind, plan[1].arch.as_str()),
            (ChangeKind::Update, "i386")
        );
        assert_eq!(plan[2].kind, ChangeKind::Remove);
        assert_eq!(plan[2].version, "470.1");
        let packages = ["nvidia-driver-535".to_owned()];
        assert!(driver_arguments(&packages, &plan[..2]).contains(&"--no-remove"));
        assert!(!driver_arguments(&packages, &plan).contains(&"--no-remove"));
    }

    #[test]
    fn the_history_counts_what_each_run_did() {
        let log = "\nStart-Date: 2026-01-01  10:00:05\nUpgrade: a:amd64 (1, 2), b:amd64 (1, 2)\n\
                   Remove: c:amd64 (1)\nEnd-Date: 2026-01-01  10:01:00\n\n\
                   Start-Date: 2026-02-02  11:30:00\nInstall: d:amd64 (3, automatic)\n";
        let past = parse_history(log);
        assert_eq!(past.len(), 2);
        assert_eq!(past[0].when, "2026-02-02 11:30");
        assert_eq!(past[0].what, "1 added");
        assert_eq!(past[1].what, "2 updated, 1 removed");
        assert_eq!(past[1].names, "a, b, c");
    }

    #[test]
    fn skip_entries_cannot_break_the_list() {
        assert!(valid_entry("linux-*"));
        assert!(valid_entry("vim=2:9.1~1"));
        for bad in ["", "a b", "a'", "-x", "a\nb"] {
            assert!(!valid_entry(bad), "{bad:?}");
        }
        assert_eq!(
            printed_list(&["a".into(), "b'c".into(), "d".into()]),
            "['a', 'd']"
        );
        assert_eq!(
            file_entries("# x\n\n a \nb\n").collect::<Vec<_>>(),
            ["a", "b"]
        );
    }

    #[test]
    fn firmware_is_read_from_the_newest_release() {
        let printed = r#"{"Devices":[{"Name":"Dock","Releases":[{"Version":"2"},{"Version":"1"}]},{"Name":"Mouse"}]}"#;
        assert_eq!(
            parse_firmware(printed),
            Some(vec![Firmware {
                device: "Dock".into(),
                version: "2".into()
            }])
        );
        assert_eq!(parse_firmware(r#"{"Devices":[]}"#), Some(Vec::new()));
        assert_eq!(parse_firmware("No updates"), None);
    }
}
