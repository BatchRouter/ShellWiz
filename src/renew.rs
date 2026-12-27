//! What is known about a new version of ShellWiz that was fetched.
//!
//! Setup installs it when the taskbar starts, keeps the version before, and
//! puts that back when the new one does not hold.
#[cfg(windows)]
pub mod fetch;
pub mod signed;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Set for the ShellWiz that setup starts, so that it does not hand over again.
pub const TRIED: &str = "SHELLWIZ_TRIED";
/// How setup is asked to install what waits.
pub const OPTION: &str = "--update";

/// Held by setup while it installs and watches. There is only one of it.
#[cfg(windows)]
pub struct Turn(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Turn {
    /// Nothing when another setup has it.
    pub fn take() -> Option<Self> {
        use windows_sys::Win32::{
            Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
            System::Threading::CreateMutexW,
        };
        let name = windows_sys::core::w!(r"Local\BatchRouter.ShellWiz.Update");
        // SAFETY: the name is a constant, and the handle is closed once.
        unsafe {
            let handle = CreateMutexW(std::ptr::null(), 0, name);
            let there = GetLastError() == ERROR_ALREADY_EXISTS;
            let turn = (!handle.is_null()).then(|| Self(handle))?;
            (!there).then_some(turn)
        }
    }
}

#[cfg(windows)]
impl Drop for Turn {
    fn drop(&mut self) {
        // SAFETY: nothing else closes it.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    /// Fetched and checked, to be installed at the next start.
    Waiting,
    /// Installed, and the version before is still there.
    Trying,
    Kept,
    /// It did not hold. This version is not offered again.
    Broken,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    pub version: String,
    pub state: State,
}

/// The three numbers of a version. Anything else is refused, because the
/// version also names a folder.
fn numbers(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.split('.').map(|part| {
        let plain = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
        plain.then(|| part.parse().ok()).flatten()
    });
    let found = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(found)
}

pub fn newer(version: &str, than: &str) -> bool {
    matches!((numbers(version), numbers(than)), (Some(new), Some(old)) if new > old)
}

pub fn folder() -> Option<PathBuf> {
    crate::settings_dir().map(|settings| settings.join("update"))
}

/// Whether new versions may be fetched and installed. That is so until someone
/// says no.
pub fn wanted(folder: &Path) -> bool {
    !folder.join("off").exists()
}

pub fn want(folder: &Path, on: bool) -> Result<(), String> {
    let place = folder.join("off");
    let done = if on {
        match std::fs::remove_file(place) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    } else {
        std::fs::create_dir_all(folder).and_then(|()| wiz_base::save::replace(&place, b""))
    };
    done.map_err(|error| format!("Could not save the choice. {error}"))
}

/// Where the files of a fetched version are.
pub fn staged(folder: &Path, version: &str) -> Option<PathBuf> {
    numbers(version).map(|_| folder.join(version))
}

pub fn read(folder: &Path) -> Option<Record> {
    let text = std::fs::read_to_string(folder.join("record.json")).ok()?;
    let record: Record = serde_json::from_str(&text).ok()?;
    numbers(&record.version).map(|_| record)
}

pub fn write(folder: &Path, record: &Record) -> Result<(), String> {
    let text = serde_json::to_string(record).map_err(|error| error.to_string())?;
    // A half written record would lose the way back.
    std::fs::create_dir_all(folder)
        .and_then(|()| wiz_base::save::replace(&folder.join("record.json"), text.as_bytes()))
        .map_err(|error| format!("Could not note the state of the update. {error}"))
}

/// What the wait for a new version ends with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Keep,
    /// It was closed before the minute was over. The next start goes on.
    Later,
    Back,
}

/// How often setup looks, and how many looks a new version gets. Looks are
/// counted, because a clock goes on while the computer sleeps.
pub const LOOK: std::time::Duration = std::time::Duration::from_millis(500);
const LOOKS: u32 = 360;

/// `ended` is how the new version ended: whether that was asked for.
pub fn verdict(state: Option<State>, ended: Option<bool>, looks: u32) -> Option<Verdict> {
    match (state, ended) {
        (Some(State::Kept), _) => Some(Verdict::Keep),
        (_, Some(true)) => Some(Verdict::Later),
        (_, Some(false)) => Some(Verdict::Back),
        _ if looks >= LOOKS => Some(Verdict::Back),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn only_one_setup_has_its_turn() {
        let first = Turn::take().unwrap();
        assert!(Turn::take().is_none());
        drop(first);
        assert!(Turn::take().is_some());
    }

    #[test]
    fn new_versions_are_wanted_until_someone_says_no() {
        let folder = std::env::temp_dir().join(format!("shellwiz-want-{}", std::process::id()));
        assert!(wanted(&folder));
        for on in [false, false, true, true] {
            want(&folder, on).unwrap();
            assert_eq!(wanted(&folder), on);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn only_plain_newer_versions_count() {
        assert!(newer("0.1.17", "0.1.16"));
        assert!(newer("0.2.0", "0.1.99"));
        for version in [
            "0.1.16", "0.1.9", "", "1", "1.2.3.4", "1.2.x", "+1.2.3", "../1.2.3",
        ] {
            assert!(!newer(version, "0.1.16"), "{version}");
        }
        assert!(staged(Path::new("x"), "..").is_none());
    }

    #[test]
    fn a_version_has_to_hold_to_be_kept() {
        use Verdict::*;
        let trying = Some(State::Trying);
        assert_eq!(verdict(trying, None, 0), None);
        assert_eq!(verdict(Some(State::Kept), None, 5), Some(Keep));
        assert_eq!(verdict(Some(State::Kept), Some(false), 5), Some(Keep));
        assert_eq!(verdict(trying, Some(false), 5), Some(Back));
        assert_eq!(verdict(trying, Some(true), 5), Some(Later));
        // It runs, but never drew anything.
        assert_eq!(verdict(trying, None, LOOKS), Some(Back));
        assert_eq!(verdict(None, None, LOOKS), Some(Back));
    }

    #[test]
    fn the_record_comes_back_and_refuses_other_folders() {
        let folder = std::env::temp_dir().join(format!("shellwiz-renew-{}", std::process::id()));
        let record = Record {
            version: "0.1.17".into(),
            state: State::Trying,
        };
        write(&folder, &record).unwrap();
        assert_eq!(read(&folder), Some(record));
        std::fs::write(
            folder.join("record.json"),
            r#"{"version":"../../x","state":"Waiting"}"#,
        )
        .unwrap();
        assert_eq!(read(&folder), None);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
