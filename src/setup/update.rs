//! Installs a version that was fetched, watches it, and puts the one before
//! back when it does not hold. It runs from the folder of the new version.
use super::{
    listed,
    local::{self, Placed},
    running,
};
use shellwiz::renew::{self, LOOK, Record, State, TRIED, Turn, Verdict};
use std::{
    path::Path,
    process::{Child, Command},
};

/// How many looks the programs get to close.
const CLOSING: u32 = 40;

pub fn run() -> Result<(), String> {
    let _turn = Turn::take().ok_or("An update is already on its way.")?;
    let folder = renew::folder().ok_or("The settings folder is not known.")?;
    let record = renew::read(&folder).ok_or("No update waits.")?;
    let source = renew::staged(&folder, &record.version).ok_or("The version is not known.")?;
    let (root, programs) = local::places()?;
    let placed = match record.state {
        State::Waiting => install(&folder, &record, &source, &root, &programs),
        State::Trying => local::reopen(&root, &programs),
        State::Kept | State::Broken => return Err("No update waits.".into()),
    };
    let placed = match placed {
        Ok(placed) => placed,
        Err(error) => {
            // The version before is untouched or back.
            start(&root)?;
            return Err(error);
        }
    };
    let mut child = match start(&root) {
        Ok(child) => Some(child),
        Err(error) => {
            shellwiz::log(&error);
            None
        }
    };
    match watch(&folder, child.as_mut()) {
        Verdict::Keep => {
            placed.keep();
            if let Err(error) = listed::add(&root) {
                shellwiz::log(&error);
            }
            shellwiz::log(&format!("Version {} is installed.", record.version));
            Ok(())
        }
        Verdict::Later => Ok(()),
        Verdict::Back => back(&folder, record, placed, &root),
    }
}

fn install(
    folder: &Path,
    record: &Record,
    source: &Path,
    root: &Path,
    programs: &Path,
) -> Result<Placed, String> {
    for look in 0.. {
        match local::check_closed(root) {
            Ok(()) => break,
            Err(error) if look == CLOSING => return Err(error),
            Err(_) => std::thread::sleep(LOOK),
        }
    }
    // An earlier try was cut off, by a power failure for example.
    if let Ok(left) = local::reopen(root, programs) {
        left.undo()?;
    }
    let placed = local::place(source, root, programs)?;
    let noted = renew::write(
        folder,
        &Record {
            state: State::Trying,
            ..record.clone()
        },
    );
    match noted {
        Ok(()) => Ok(placed),
        // Without the note nobody would know that there is a way back.
        Err(error) => match placed.undo() {
            Ok(()) => Err(error),
            Err(more) => Err(format!("{error}\n{more}")),
        },
    }
}

fn start(root: &Path) -> Result<Child, String> {
    Command::new(root.join("ShellWiz.exe"))
        .env(TRIED, "1")
        .spawn()
        .map_err(|error| format!("Could not start ShellWiz. {error}"))
}

fn watch(folder: &Path, mut child: Option<&mut Child>) -> Verdict {
    for looks in 0.. {
        let ended = match &mut child {
            Some(child) => child
                .try_wait()
                .ok()
                .flatten()
                .map(|status| status.success()),
            None => Some(false),
        };
        let state = renew::read(folder).map(|record| record.state);
        if let Some(verdict) = renew::verdict(state, ended, looks) {
            return verdict;
        }
        std::thread::sleep(LOOK);
    }
    Verdict::Back
}

fn back(folder: &Path, record: Record, placed: Placed, root: &Path) -> Result<(), String> {
    let version = record.version.clone();
    shellwiz::log(&format!(
        "Version {version} did not hold. The one before comes back."
    ));
    running::end_all(&root.join("ShellWiz.exe"));
    let undone = placed.undo();
    if undone.is_ok() {
        renew::write(
            folder,
            &Record {
                state: State::Broken,
                ..record
            },
        )?;
    }
    start(root)?;
    undone.map(|()| shellwiz::log("The version before is back."))
}
