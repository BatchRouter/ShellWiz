//! The keys on the screen: whether they are wanted, and the parts that draw
//! and follow them.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

mod accents;
pub mod draw;
pub mod layout;
#[cfg(target_os = "linux")]
#[path = "linux/screen_keys.rs"]
pub mod native;
pub mod press;

use std::sync::atomic::{AtomicBool, Ordering};

static OPEN: AtomicBool = AtomicBool::new(false);

pub fn is_open() -> bool {
    OPEN.load(Ordering::Acquire)
}

pub fn show(on: bool) {
    OPEN.store(on, Ordering::Release);
    #[cfg(target_os = "linux")]
    crate::native::wake();
}

pub fn toggle() {
    show(!is_open());
}

/// The one Windows has, which its makers keep working with other apps.
#[cfg(windows)]
pub fn open_of_windows() -> Result<(), &'static str> {
    use std::os::windows::process::CommandExt;
    // It may only be started the way a person starts it.
    let started = std::process::Command::new("cmd")
        .args(["/C", "start", "", "osk.exe"])
        .creation_flags(0x0800_0000)
        .status();
    let failed = "The on-screen keyboard of Windows did not start.";
    match started {
        Ok(status) if status.success() => Ok(()),
        _ => Err(failed),
    }
}

#[cfg(test)]
mod tests;
