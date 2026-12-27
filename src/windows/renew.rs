//! Hands over to setup when a new version waits, and tells it that this one holds.
use shellwiz::renew::{self, OPTION, State, Turn};
use std::{process::Command, sync::Once, time::Duration};

/// How long a new version has to stay after it drew something.
const HOLD: Duration = Duration::from_secs(60);

/// Between two looks for a newer version.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Whether setup took over. This process has to end then, so that its file can be replaced.
pub fn hand_over() -> bool {
    let plain = std::env::args_os()
        .skip(1)
        .all(|argument| argument == "--current");
    // Without Explorer no version would start, and the new one would look broken.
    if !plain || crate::keeper::tried() || crate::current::explorer_bar() == 0 {
        return false;
    }
    let Some(folder) = renew::folder() else {
        return false;
    };
    let Some(mut record) = renew::read(&folder) else {
        return false;
    };
    if !matches!(record.state, State::Waiting | State::Trying) || !installed() {
        return false;
    }
    // A trial has to end, also when the person switched this off meanwhile.
    if record.state == State::Waiting && !renew::wanted(&folder) {
        return false;
    }
    // Setup that is at work already started this one.
    if Turn::take().is_none() {
        return false;
    }
    let setup =
        renew::staged(&folder, &record.version).map(|files| files.join("ShellWizSetup.exe"));
    let started = setup
        .ok_or_else(|| "Its folder is not known.".to_owned())
        .and_then(|setup| {
            Command::new(setup)
                .arg(OPTION)
                .spawn()
                .map_err(|error| error.to_string())
        });
    match started {
        Ok(_) => {
            crate::log(&format!("Setup goes on with version {}.", record.version));
            true
        }
        Err(error) => {
            crate::log(&format!("The update could not start. {error}"));
            record.state = State::Broken;
            if let Err(error) = renew::write(&folder, &record) {
                crate::log(&error);
            }
            false
        }
    }
}

/// A copy that was only unpacked somewhere is not what setup replaces.
fn installed() -> bool {
    let here = std::env::current_exe().and_then(std::fs::canonicalize);
    let there = shellwiz::signin::installation_root()
        .map(|root| std::fs::canonicalize(root.join("ShellWiz.exe")));
    matches!((here, there), (Ok(here), Ok(Ok(there))) if here == there)
}

/// Whether this copy gets new versions by itself.
pub fn offered() -> bool {
    static OFFERED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFFERED.get_or_init(|| renew::signed::KEY.is_some() && installed())
}

/// Looks for a newer version now and then, while the taskbar runs.
pub fn look() {
    if !offered() {
        return;
    }
    std::thread::spawn(|| {
        // The start belongs to the taskbar, and a new version has to hold first.
        std::thread::sleep(HOLD * 3);
        let mut last = None;
        loop {
            // A long sleep stands still while the computer sleeps, the clock does not.
            let due = last.is_none_or(|last: std::time::SystemTime| {
                last.elapsed().map_or(true, |passed| passed >= DAY)
            });
            if due && let Some(folder) = renew::folder() {
                last = Some(std::time::SystemTime::now());
                match renew::fetch::look(&folder, env!("CARGO_PKG_VERSION")) {
                    Ok(Some(version)) => {
                        crate::log(&format!("Version {version} waits for the next start."));
                    }
                    Ok(None) => {}
                    Err(error) => crate::log(&format!("No new version. {error}")),
                }
            }
            std::thread::sleep(Duration::from_secs(15 * 60));
        }
    });
}

/// Whether this version is new and can still be taken back.
pub fn trying() -> bool {
    crate::keeper::tried()
        && renew::folder()
            .and_then(|folder| renew::read(&folder))
            .is_some_and(|record| record.state == State::Trying)
}

/// Called after every frame.
pub fn drawn() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::thread::spawn(|| {
            let Some(folder) = renew::folder() else {
                return;
            };
            let trying = |record: &renew::Record| record.state == State::Trying;
            if !renew::read(&folder).is_some_and(|record| trying(&record)) {
                return;
            }
            std::thread::sleep(HOLD);
            // Setup may have changed its mind meanwhile.
            if let Some(mut record) = renew::read(&folder).filter(trying) {
                record.state = State::Kept;
                match renew::write(&folder, &record) {
                    Ok(()) => crate::log(&format!("Version {} holds.", record.version)),
                    Err(error) => crate::log(&error),
                }
            }
        });
    });
}
