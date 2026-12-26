//! Who hears the codes: our own window manager, which does all of it itself,
//! or a listener of ours on an X session.

#[path = "codes/a11y.rs"]
mod a11y;
#[path = "codes/keymap.rs"]
mod keymap;
#[path = "codes/x11.rs"]
mod x11;

use super::store::Saved;
use crate::wm::ours::{self, Ask};

pub enum Listener {
    /// The window manager has the codes, and the clock of the shell.
    Ours {
        ask: Saved,
        offset: i64,
    },
    X11(#[allow(dead_code, reason = "dropping it stops it")] x11::Listener),
}

impl Listener {
    pub fn start(saved: &Saved) -> Result<Self, String> {
        if ours::get().is_none() {
            return x11::Listener::start(saved).map(Self::X11);
        }
        let offset = offset();
        send(saved, offset)?;
        let ask = saved.clone();
        Ok(Self::Ours { ask, offset })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        if matches!(self, Self::Ours { .. }) {
            // Without any codes it forgets them and listens no more.
            let none = Saved {
                codes: Vec::new(),
                ..Saved::default()
            };
            if let Err(error) = send(&none, 0) {
                crate::log(&error);
            }
        }
    }
}

fn send(saved: &Saved, offset: i64) -> Result<(), String> {
    let ours = ours::get().ok_or("The window manager is gone.")?;
    let codes = saved.codes.iter();
    ours.ask(&Ask::Codes {
        codes: codes
            .map(|one| (one.code.clone(), one.text.clone()))
            .collect(),
        off: saved.off.clone(),
        offset,
    })
}

/// Tells the window manager when the clock changes, as for the summer.
pub fn follow(listener: &mut Option<Listener>) {
    let Some(Listener::Ours { ask, offset }) = listener else {
        return;
    };
    let now = self::offset();
    if now != *offset && send(ask, now).is_ok() {
        *offset = now;
    }
}

/// Other Wayland desktops keep the keys of their apps to themselves.
pub fn supported() -> bool {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var("XDG_SESSION_TYPE").is_ok_and(|kind| kind == "wayland");
    ours::get().is_some() || !wayland
}

/// Seconds that the clock of this place is ahead of 1970 in Greenwich.
fn offset() -> i64 {
    // SAFETY: it only writes into the two values of this function.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut parts: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut parts).is_null() {
            return 0;
        }
        // It is smaller on some computers.
        #[allow(clippy::useless_conversion)]
        i64::from(parts.tm_gmtoff)
    }
}

pub fn local_now() -> i64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(0, |since| since.as_secs() as i64) + offset()
}
