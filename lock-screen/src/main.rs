//! The lock screen.
//!
//! The window manager hides everything until this program says that the person
//! is back. If the program ends in any other way, the screen stays locked and
//! the window manager starts it again.
//!
//! Passwords are checked by a second process of this program, so that nothing
//! PAM loads can touch the one that holds the lock.

#[cfg(target_os = "linux")]
mod asking;
#[cfg(target_os = "linux")]
mod brush;
#[cfg(target_os = "linux")]
mod check;
#[cfg(target_os = "linux")]
mod face;
#[cfg(target_os = "linux")]
mod person;
#[cfg(target_os = "linux")]
#[path = "../../window-manager/src/raster.rs"]
mod raster;
#[cfg(target_os = "linux")]
mod screen;
#[cfg(target_os = "linux")]
mod secret;

#[cfg(target_os = "linux")]
fn main() -> std::process::ExitCode {
    secret::keep_out();
    let first = std::env::args_os().nth(1);
    if first.as_deref() == Some(asking::CHECK.as_ref()) {
        return check::run();
    }
    if first.is_some() {
        eprintln!("This program locks the screen. It takes no options.");
        return std::process::ExitCode::from(2);
    }
    match screen::run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("The lock screen ended: {error}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("This lock screen is only for Linux.");
}
