//! Removes the installed programs, which brings the desktop of Windows back.
use super::{listed, local, running};
use shellwiz::renew::{self, LOOK, Turn};
use std::{path::Path, process::Command};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_ICONERROR, MB_ICONINFORMATION, MB_ICONQUESTION, MB_YESNO, MessageBoxW,
};

pub const OPTION: &str = "--remove";
/// Without a question and without an answer.
pub const QUIET: &str = "--quiet";

/// How many looks the taskbar gets to close.
const CLOSING: u32 = 60;

fn say(text: &str, kind: u32) -> i32 {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: both texts end with zero.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            windows_sys::core::w!("ShellWiz Setup"),
            kind,
        )
    }
}

pub fn run(quiet: bool) -> Result<(), String> {
    let (root, programs) = local::places()?;
    let here = std::env::current_exe().map_err(|error| error.to_string())?;
    let inside = |path: &Path| match (path.canonicalize(), root.canonicalize()) {
        (Ok(path), Ok(root)) => path.starts_with(root),
        _ => false,
    };
    if inside(&here) {
        return from_elsewhere(&here, quiet);
    }
    let question = "Remove ShellWiz, FileWiz and KeyWiz?\n\nThe taskbar of Windows comes back. \
        Your settings and the downloaded tools stay.";
    if !quiet && say(question, MB_YESNO | MB_ICONQUESTION) != IDYES {
        return Ok(());
    }
    let done = take_away(&root, &programs);
    match &done {
        Ok(left) => shellwiz::log(&format!("Setup removed the programs. {left}")),
        Err(error) => shellwiz::log(&format!("Setup removed nothing more. {error}")),
    }
    match done {
        Ok(left) if !quiet => {
            say(
                format!("ShellWiz is removed. {left}").trim(),
                MB_ICONINFORMATION,
            );
            Ok(())
        }
        Ok(_) => Ok(()),
        Err(error) => {
            if !quiet {
                say(&error, MB_ICONERROR);
            }
            Err(error)
        }
    }
}

/// A running program cannot delete itself, so a copy does it.
fn from_elsewhere(here: &Path, quiet: bool) -> Result<(), String> {
    let folder = std::env::temp_dir().join(format!("ShellWiz-remove-{}", std::process::id()));
    let copy = folder.join(listed::SETUP);
    std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::copy(here, &copy))
        .and_then(|_| {
            let mut command = Command::new(&copy);
            command.arg(OPTION).current_dir(&folder);
            if quiet {
                command.arg(QUIET);
            }
            command.spawn()
        })
        .map(|_| ())
        .map_err(|error| format!("Could not start removing. {error}"))
}

/// The guards already did this, unless they were ended by force.
fn give_back(taskbar: &Path) {
    let Ok(mut child) = Command::new(taskbar).arg("--give-back").spawn() else {
        return;
    };
    for _ in 0..20 {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(LOOK);
    }
    // An older version may not know this.
    let _ = child.kill();
    let _ = child.wait();
}

/// Returns what stayed and why.
fn take_away(root: &Path, programs: &Path) -> Result<String, String> {
    local::check_signin_policy()?;
    let _turn = Turn::take().ok_or("An update is being installed. Try again in a few minutes.")?;
    let taskbar = root.join("ShellWiz.exe");
    running::ask_to_close(&taskbar);
    for look in 0.. {
        if !running::any(&taskbar) {
            break;
        }
        if look == CLOSING {
            return Err("Close ShellWiz with Exit taskbar first, then try again.".into());
        }
        std::thread::sleep(LOOK);
    }
    give_back(&taskbar);
    let left = local::remove(root, programs)?;
    listed::remove(root)?;
    if let Some(folder) = renew::folder()
        && folder.is_dir()
    {
        std::fs::remove_dir_all(&folder)
            .map_err(|error| format!("Could not remove a waiting update. {error}"))?;
    }
    Ok(if left.is_empty() {
        String::new()
    } else {
        format!(
            "These were changed by something else and stay: {}.",
            left.join(", ")
        )
    })
}
