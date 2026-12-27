//! What Windows knows about the installed programs: the entry in its list of
//! apps, and whether the taskbar starts when someone signs in.
use crate::registry::{self, Key};
use std::path::Path;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD};

pub const SETUP: &str = "ShellWizSetup.exe";
const NAME: &str = "ShellWiz";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
/// Where Task Manager keeps what someone turned off.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const APPS: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\ShellWiz";

fn command(root: &Path) -> String {
    format!("\"{}\"", root.join("ShellWiz.exe").display())
}

pub fn starts() -> bool {
    let off = Key::open(HKEY_CURRENT_USER, APPROVED, 0)
        .and_then(|key| key.bytes(NAME))
        .is_some_and(|bytes| bytes.first() == Some(&3));
    registry::read(RUN, NAME).is_some() && !off
}

pub fn set_starts(root: &Path, on: bool) -> Result<(), String> {
    registry::remove(HKEY_CURRENT_USER, APPROVED, NAME)?;
    if on {
        registry::set_text(HKEY_CURRENT_USER, RUN, NAME, &command(root))
    } else {
        registry::remove(HKEY_CURRENT_USER, RUN, NAME)
    }
}

/// Puts setup beside the programs, for the button of Windows that removes them.
pub fn add(root: &Path) -> Result<(), String> {
    let here = std::env::current_exe().map_err(|error| error.to_string())?;
    let setup = root.join(SETUP);
    let same = |path: &Path| std::fs::canonicalize(path).ok();
    if same(&here) != same(&setup) {
        std::fs::read(&here)
            .and_then(|bytes| wiz_base::save::replace(&setup, &bytes))
            .map_err(|error| format!("Could not keep a copy of setup. {error}"))?;
    }
    let remove = format!("\"{}\" {}", setup.display(), super::remove::OPTION);
    for (name, text) in [
        ("DisplayName", NAME),
        ("DisplayVersion", env!("CARGO_PKG_VERSION")),
        ("Publisher", "BatchRouter"),
        ("DisplayIcon", &root.join("ShellWiz.exe").to_string_lossy()),
        ("InstallLocation", &root.to_string_lossy()),
        ("UninstallString", &remove),
        (
            "QuietUninstallString",
            &format!("{remove} {}", super::remove::QUIET),
        ),
    ] {
        registry::set_text(HKEY_CURRENT_USER, APPS, name, text)?;
    }
    for name in ["NoModify", "NoRepair"] {
        registry::set(
            HKEY_CURRENT_USER,
            APPS,
            name,
            REG_DWORD,
            &1_u32.to_le_bytes(),
        )?;
    }
    Ok(())
}

pub fn remove(root: &Path) -> Result<(), String> {
    set_starts(root, false)?;
    registry::remove_key(HKEY_CURRENT_USER, APPS)
}
