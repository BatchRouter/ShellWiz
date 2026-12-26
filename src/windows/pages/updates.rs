//! Updates, read through the Windows Update Agent. Installing needs an
//! administrator and restarts, so it stays in the page of the system.
use crate::dates;
use std::{
    sync::{Mutex, MutexGuard},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::{
    Win32::{
        Foundation::{SYSTEMTIME, VARIANT_BOOL},
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
                CoUninitialize,
            },
            UpdateAgent::*,
            Variant::{VT_DATE, VariantTimeToSystemTime},
        },
    },
    core::{BSTR, Result},
};

/// What Windows would offer now.
const WAITING: &str = "IsInstalled=0 and IsHidden=0";
const HISTORY: i32 = 30;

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
    pub ready: Vec<Update>,
    pub held: Vec<Update>,
    pub ignored: Vec<Update>,
    /// How long ago Windows last looked.
    pub checked: Option<Duration>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restart {
    /// Windows asks only for the computer to be restarted.
    #[allow(dead_code)]
    Session,
    Computer,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    #[default]
    Updates,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    #[default]
    Idle,
    Reading,
    Checking,
}

impl Activity {
    pub fn free(self) -> bool {
        self == Self::Idle
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub activity: Activity,
    pub listing: Option<std::result::Result<Listing, String>>,
    pub failure: Option<String>,
    pub done: Option<&'static str>,
    pub restart: Option<Restart>,
    pub finished: u32,
    read_at: Option<Instant>,
    /// Windows does not count a search of a program as its own last one.
    searched_at: Option<Instant>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past {
    pub when: String,
    pub what: &'static str,
    pub names: String,
}

static STATE: Mutex<State> = Mutex::new(State {
    activity: Activity::Idle,
    listing: None,
    failure: None,
    done: None,
    restart: None,
    finished: 0,
    read_at: None,
    searched_at: None,
});

fn shared() -> MutexGuard<'static, State> {
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn state() -> State {
    let mut state = shared().clone();
    if let (Some(at), Some(Ok(listing))) = (state.searched_at, &mut state.listing) {
        listing.checked = Some(at.elapsed());
    }
    state
}

pub fn load(older_than: Duration) {
    let stale = shared().read_at.is_none_or(|at| at.elapsed() >= older_than);
    if stale {
        start(Activity::Reading);
    }
}

pub fn check() {
    start(Activity::Checking);
}

/// `Reading` asks only what Windows already knows, and `Checking` asks Microsoft.
fn start(activity: Activity) {
    {
        let mut state = shared();
        if !state.activity.free() {
            return;
        }
        state.activity = activity;
        state.failure = None;
    }
    thread::spawn(move || {
        let online = activity == Activity::Checking;
        let listing = with_com(|| search(online));
        let restart = with_com(restart_needed).unwrap_or(false);
        let mut state = shared();
        state.activity = Activity::Idle;
        state.restart = restart.then_some(Restart::Computer);
        match listing {
            Ok(listing) => {
                state.listing = Some(Ok(listing));
                if online {
                    state.searched_at = Some(Instant::now());
                }
            }
            Err(error) => {
                let text = format!("Windows could not look for updates: {}", error.message());
                // A list that could not be read again must not hide the one shown.
                match &state.listing {
                    Some(Ok(_)) => state.failure = Some(text),
                    _ => state.listing = Some(Err(text)),
                }
            }
        }
        state.read_at = Some(Instant::now());
        state.finished += 1;
    });
}

/// Every thread that talks to COM has to say so, and take it back.
fn with_com<T>(work: impl FnOnce() -> Result<T>) -> Result<T> {
    // SAFETY: balanced below, and `work` keeps nothing of it.
    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let result = work();
    if started.is_ok() {
        // SAFETY: this thread began it above.
        unsafe { CoUninitialize() };
    }
    result
}

fn searcher() -> Result<IUpdateSearcher> {
    // SAFETY: the class and the interface belong together.
    unsafe {
        let session: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER)?;
        session.CreateUpdateSearcher()
    }
}

fn search(online: bool) -> Result<Listing> {
    let searcher = searcher()?;
    // SAFETY: calls on objects that live in this function.
    unsafe {
        searcher.SetOnline(VARIANT_BOOL::from(online))?;
        let found = searcher.Search(&BSTR::from(WAITING))?.Updates()?;
        let mut ready = Vec::new();
        for index in 0..found.Count()? {
            ready.push(update(&found.get_Item(index)?)?);
        }
        ready.sort_by_key(|update| (!update.security, update.name.to_lowercase()));
        Ok(Listing {
            ready,
            checked: last_search(),
            ..Default::default()
        })
    }
}

fn update(update: &IUpdate) -> Result<Update> {
    // SAFETY: calls on an object of the caller.
    unsafe {
        let name = update.Title()?.to_string();
        let severity = update.MsrcSeverity().map(|text| !text.is_empty());
        let categories = update.Categories()?;
        let mut security = severity.unwrap_or(false);
        for index in 0..categories.Count()? {
            let category = categories.get_Item(index)?.Name()?.to_string();
            security |= category.starts_with("Security");
        }
        let articles = update.KBArticleIDs()?;
        let version = match articles.Count()? {
            0 => String::new(),
            _ => format!("KB{}", articles.get_Item(0)?),
        };
        Ok(Update {
            id: name.clone(),
            name,
            version,
            arch: String::new(),
            summary: String::new(),
            security,
        })
    }
}

/// An OLE date counts days from the end of 1899, in UTC here.
fn age(date: f64, now: SystemTime) -> Option<Duration> {
    let seconds = (date - 25_569.) * 86_400.;
    if seconds <= 0. {
        return None;
    }
    let then = UNIX_EPOCH + Duration::from_secs_f64(seconds);
    now.duration_since(then).ok()
}

fn last_search() -> Option<Duration> {
    // SAFETY: the variant is read as a date only when it says that it is one.
    unsafe {
        let automatic: IAutomaticUpdates2 =
            CoCreateInstance(&AutomaticUpdates, None, CLSCTX_INPROC_SERVER).ok()?;
        let value = automatic.Results().ok()?.LastSearchSuccessDate().ok()?;
        let inner = &value.Anonymous.Anonymous;
        let date = (inner.vt == VT_DATE).then(|| inner.Anonymous.date)?;
        age(date, SystemTime::now())
    }
}

fn restart_needed() -> Result<bool> {
    // SAFETY: the class and the interface belong together.
    unsafe {
        let system: ISystemInformation =
            CoCreateInstance(&SystemInformation, None, CLSCTX_INPROC_SERVER)?;
        Ok(system.RebootRequired()?.as_bool())
    }
}

fn day(date: f64) -> String {
    let mut utc = SYSTEMTIME::default();
    // SAFETY: a room of this function.
    if unsafe { VariantTimeToSystemTime(date, &mut utc) } == 0 {
        return String::new();
    }
    // The same record, as the other crate of Windows knows it.
    let utc = windows_sys::Win32::Foundation::SYSTEMTIME {
        wYear: utc.wYear,
        wMonth: utc.wMonth,
        wDayOfWeek: utc.wDayOfWeek,
        wDay: utc.wDay,
        wHour: utc.wHour,
        wMinute: utc.wMinute,
        wSecond: utc.wSecond,
        wMilliseconds: utc.wMilliseconds,
    };
    dates::local(&utc)
        .and_then(|local| dates::short_date(&local))
        .unwrap_or_default()
}

fn what(operation: UpdateOperation, result: OperationResultCode) -> &'static str {
    if result == orcFailed || result == orcAborted {
        "Did not work"
    } else if operation == uoUninstallation {
        "Removed"
    } else {
        "Installed"
    }
}

fn past() -> Result<Vec<Past>> {
    let searcher = searcher()?;
    // SAFETY: calls on objects that live in this function.
    unsafe {
        let count = searcher.GetTotalHistoryCount()?.min(HISTORY);
        if count <= 0 {
            return Ok(Vec::new());
        }
        let entries = searcher.QueryHistory(0, count)?;
        let mut found = Vec::new();
        for index in 0..entries.Count()? {
            let entry = entries.get_Item(index)?;
            found.push(Past {
                when: day(entry.Date()?),
                what: what(entry.Operation()?, entry.ResultCode()?),
                names: entry.Title()?.to_string(),
            });
        }
        Ok(found)
    }
}

/// What was installed lately, newest first.
pub fn history() -> Vec<Past> {
    with_com(past).unwrap_or_else(|error| {
        shellwiz::log(&format!(
            "The history of updates could not be read: {error}"
        ));
        Vec::new()
    })
}

pub fn open_update_page() {
    if !crate::machine::open_page("windowsupdate") {
        shared().failure = Some("Windows could not open its page for updates.".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_results_are_read() {
        let now = UNIX_EPOCH + Duration::from_secs(86_400 * 2);
        assert_eq!(age(25_570., now), Some(Duration::from_secs(86_400)));
        assert_eq!(age(0., now), None);
        assert_eq!(what(uoInstallation, orcSucceeded), "Installed");
        assert_eq!(what(uoUninstallation, orcSucceeded), "Removed");
        assert_eq!(what(uoInstallation, orcFailed), "Did not work");
        assert!(day(45_000.).contains("23"));
    }

    #[test]
    fn this_computer_answers_about_its_updates() {
        // What it answers depends on the computer, so only the calls are tried.
        let _ = with_com(restart_needed);
        let _ = with_com(|| search(false));
        assert!(history().len() <= HISTORY as usize);
    }
}
