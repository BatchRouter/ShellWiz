//! Brings the program back after a crash.
//!
//! The process that was started only waits for a copy of itself, which shows
//! the taskbar. After three ends within a minute the copy starts with less,
//! and after the fourth it is left alone.
use std::{
    path::{Path, PathBuf},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(target_os = "linux")]
mod last;
pub mod notice;
mod run;
pub mod scrub;
pub mod watch;
pub use run::keep;

/// Set for the copy that is kept.
const KEPT: &str = "SHELLWIZ_KEPT";
const SAFE: &str = "SHELLWIZ_SAFE";
/// Set when it is not the first copy of this keeper.
const LATER: &str = "SHELLWIZ_LATER";
/// The settings page that was open before a crash.
const PAGE: &str = "SHELLWIZ_PAGE";
const WINDOW: u64 = 60_000;

static KEPT_HERE: AtomicBool = AtomicBool::new(false);
static SAFE_HERE: AtomicBool = AtomicBool::new(false);
#[cfg(target_os = "linux")]
static AGAIN_HERE: AtomicBool = AtomicBool::new(false);
/// Setup started this version and watches it.
#[cfg(windows)]
static TRIED_HERE: AtomicBool = AtomicBool::new(false);
static OPEN_PAGE: OnceLock<String> = OnceLock::new();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Restart,
    /// Start again with what most often breaks turned off.
    Safe,
    GiveUp,
}

/// What follows an end that nobody asked for. `ends` are the times of the
/// earlier ones, in thousandths of a second.
pub fn decide(ends: &mut Vec<u64>, now: u64) -> Next {
    ends.retain(|end| now.abs_diff(*end) < WINDOW);
    ends.push(now);
    match ends.len() {
        ..3 => Next::Restart,
        3 => Next::Safe,
        _ => Next::GiveUp,
    }
}

/// Reads what the keeper said. Has to run before there is a second thread.
pub fn begin() {
    let set = |name| std::env::var_os(name).is_some();
    KEPT_HERE.store(set(KEPT), Ordering::Release);
    SAFE_HERE.store(set(SAFE), Ordering::Release);
    #[cfg(windows)]
    TRIED_HERE.store(set(shellwiz::renew::TRIED), Ordering::Release);
    if let Ok(page) = std::env::var(PAGE) {
        let _ = OPEN_PAGE.set(page);
    }
    #[cfg(target_os = "linux")]
    {
        AGAIN_HERE.store(set(LATER), Ordering::Release);
        crate::panel_guard::adopt();
    }
    // Apps started from the taskbar must not take these over.
    for name in [KEPT, SAFE, LATER, PAGE, shellwiz::renew::TRIED] {
        // SAFETY: nothing else runs yet.
        unsafe { std::env::remove_var(name) };
    }
}

/// Whether this process still needs someone to wait for it.
pub fn wanted() -> bool {
    let has = |wanted: &str| std::env::args_os().any(|argument| argument == wanted);
    // Live mode has its own restart, and goes back to the version before.
    !kept() && !has("--live") && !has("--verify-shell") && !has("--render")
}

pub fn kept() -> bool {
    KEPT_HERE.load(Ordering::Acquire)
}

/// Whether another copy ran before in this session, so that what happens once
/// at sign-in has happened.
#[cfg(target_os = "linux")]
pub fn again() -> bool {
    AGAIN_HERE.load(Ordering::Acquire)
}

/// Whether this process starts with less, after it crashed again and again.
pub fn safe() -> bool {
    SAFE_HERE.load(Ordering::Acquire) || std::env::args_os().any(|argument| argument == "--safe")
}

#[cfg(windows)]
pub fn tried() -> bool {
    TRIED_HERE.load(Ordering::Acquire)
}

pub fn set_safe(on: bool) {
    SAFE_HERE.store(on, Ordering::Release);
}

/// Has a new process start with less.
#[cfg(target_os = "linux")]
pub fn make_safe(command: &mut std::process::Command) {
    command.env(SAFE, "1");
}

pub fn open_page() -> Option<&'static str> {
    OPEN_PAGE.get().map(String::as_str)
}

/// A file of this session that a restart of the computer removes.
fn file(name: &str) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    return match crate::trial::folder() {
        Some(trial) => Some(trial.join(name)),
        None => crate::current::runtime_path().map(|path| path.with_extension(name)),
    };
    #[cfg(not(target_os = "linux"))]
    Some(std::env::temp_dir().join(format!("ShellWiz.{name}")))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as u64)
}

fn count(path: &Path, now: u64) -> Next {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut ends: Vec<u64> = text.lines().filter_map(|line| line.parse().ok()).collect();
    let next = decide(&mut ends, now);
    let text: String = ends.iter().map(|end| format!("{end}\n")).collect();
    let folder = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    if let Err(error) = folder.and_then(|()| std::fs::write(path, text)) {
        crate::log(&format!("Counting crashes: {error}"));
    }
    next
}

/// Notes that a part ended by itself, and says what to do about it.
pub fn note(part: &str) -> Next {
    static HERE: std::sync::Mutex<Vec<(String, u64)>> = std::sync::Mutex::new(Vec::new());
    if let Some(path) = file(&format!("{}.crashes", plain(part))) {
        return count(&path, now());
    }
    // Without a folder for it, the count lasts as long as this process.
    let mut here = HERE.lock().unwrap_or_else(|held| held.into_inner());
    let mine = |(name, _): &&(String, u64)| name == part;
    let mut ends: Vec<u64> = here.iter().filter(mine).map(|(_, end)| *end).collect();
    let next = decide(&mut ends, now());
    here.retain(|(name, _)| name != part);
    here.extend(ends.into_iter().map(|end| (part.to_owned(), end)));
    next
}

/// Forgets the ends of a part, when somebody asked to try again.
pub fn forget(part: &str) {
    if let Some(path) = file(&format!("{}.crashes", plain(part))) {
        let _ = std::fs::remove_file(path);
    }
}

fn plain(part: &str) -> String {
    part.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Runs something until it ends well, or has failed four times in a minute.
/// Windows uses it for the desktop that stands in for Explorer's.
pub fn until_given_up(
    mut run: impl FnMut() -> Result<(), String>,
    ending: impl Fn() -> bool,
) -> Result<(), String> {
    let mut ends = Vec::new();
    loop {
        let Err(error) = run() else { return Ok(()) };
        if ending() {
            return Err(error);
        }
        match decide(&mut ends, now()) {
            Next::GiveUp => return Err(error),
            next => set_safe(next == Next::Safe),
        }
        crate::log(&format!("Starting the desktop again: {error}"));
    }
}

/// Ends the process on purpose, for tries in the test box. `SHELLWIZ_CRASH`
/// names a part, and after a colon how many thousandths of a second to wait.
/// It exits and does not abort, so the system writes no crash report.
pub fn crash_if_asked(part: &str) {
    #[cfg(debug_assertions)]
    if let Ok(asked) = std::env::var("SHELLWIZ_CRASH") {
        let (which, wait) = asked.split_once(':').unwrap_or((&asked, "1500"));
        if which == part {
            let wait = std::time::Duration::from_millis(wait.parse().unwrap_or(1500));
            std::thread::spawn(move || {
                std::thread::sleep(wait);
                std::process::exit(101);
            });
        }
    }
    let _ = part;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_third_end_in_a_minute_starts_with_less_and_the_fourth_is_the_last() {
        let mut ends = Vec::new();
        let next: Vec<_> = [0, 1_000, 2_000, 3_000]
            .map(|at| decide(&mut ends, at))
            .into();
        assert_eq!(
            next,
            [Next::Restart, Next::Restart, Next::Safe, Next::GiveUp]
        );
        // A minute later it starts fresh.
        assert_eq!(decide(&mut ends, 90_000), Next::Restart);
    }

    #[test]
    fn ends_that_are_far_apart_never_add_up() {
        let mut ends = Vec::new();
        for turn in 0..10 {
            assert_eq!(decide(&mut ends, turn * 31_000), Next::Restart);
        }
    }

    #[test]
    fn the_count_is_kept_in_a_file() {
        let folder = std::env::temp_dir().join(format!("shellwiz-keeper-{}", std::process::id()));
        let path = folder.join("taskbar.crashes");
        assert_eq!(count(&path, 100), Next::Restart);
        assert_eq!(count(&path, 200), Next::Restart);
        assert_eq!(count(&path, 300), Next::Safe);
        std::fs::write(&path, "nonsense\n").unwrap();
        assert_eq!(count(&path, 400), Next::Restart);
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Windows starts Explorer's taskbar again when this gives up.
    #[test]
    fn a_desktop_that_always_fails_is_given_up() {
        let mut tries = 0;
        let result = until_given_up(
            || {
                tries += 1;
                Err("broken".into())
            },
            || false,
        );
        assert_eq!((tries, result), (4, Err("broken".to_owned())));
        set_safe(false);
        let mut tries = 0;
        let ending = until_given_up(
            || {
                tries += 1;
                Err("shutting down".into())
            },
            || true,
        );
        assert!(ending.is_err() && tries == 1);
    }

    #[test]
    fn a_part_has_a_plain_name() {
        assert_eq!(plain("--display-bar HDMI-1"), "--display-bar-HDMI-1");
        assert_eq!(plain("a/../b"), "a----b");
    }
}
