//! Hears about copies, reads them and offers a chosen one. Our own window
//! manager hands the clipboard to the shell; elsewhere the X server does.

#[path = "clips/wayland.rs"]
mod wayland;
#[path = "clips/x11.rs"]
mod x11;

use super::{list::Content, skip};
use crate::wm::ours;
use std::{
    os::fd::RawFd,
    time::{Duration, Instant},
};
use zbus::blocking::{Connection as Bus, Proxy};

/// How long a program gets to hand over what it has.
const PATIENCE: Duration = Duration::from_secs(2);
const IMAGE: &str = "image/png";
const TEXTS: [&str; 4] = [
    "UTF8_STRING",
    "text/plain;charset=utf-8",
    "text/plain",
    "STRING",
];

/// Listens until the last of these is gone.
#[derive(Clone)]
pub enum Listener {
    X11(x11::Listener),
    Wayland(wayland::Listener),
}

impl Listener {
    pub fn start() -> Result<Self, String> {
        // Asking for our window manager opens the line to it, and the
        // clipboard is only shown to who is on that line.
        match ours::get() {
            Some(_) => wayland::Listener::start().map(Self::Wayland),
            None => x11::Listener::start().map(Self::X11),
        }
    }

    /// Puts this on the clipboard until something else is copied.
    pub fn offer(&self, content: &Content) -> Result<(), String> {
        match self {
            Self::X11(listener) => listener.offer(content),
            Self::Wayland(listener) => listener.offer(content),
        }
    }
}

fn text(kind: &str, bytes: Vec<u8>) -> Option<String> {
    if kind == "STRING" {
        // Latin-1: each byte is the number of its character.
        Some(bytes.into_iter().map(char::from).collect())
    } else {
        String::from_utf8(bytes).ok()
    }
}

/// Waits for one of these, not longer than until then. No end waits for ever.
fn ready(waits: &mut [libc::pollfd], until: Option<Instant>) -> bool {
    let left = match until {
        None => -1,
        Some(until) => match until.checked_duration_since(Instant::now()) {
            Some(left) => left.as_millis() as i32 + 1,
            None => return false,
        },
    };
    // SAFETY: the entries are ours, and their files are open for this call.
    unsafe { libc::poll(waits.as_mut_ptr(), waits.len() as libc::nfds_t, left) != 0 }
}

fn wait(fd: RawFd, events: i16) -> libc::pollfd {
    libc::pollfd {
        fd,
        events,
        revents: 0,
    }
}

pub fn locked() -> bool {
    if let Some(ours) = ours::get() {
        return ours.desk().locked;
    }
    // Other desktops say so on the session bus.
    let Ok(bus) = Bus::session() else {
        return false;
    };
    ["org.cinnamon", "org.gnome", "org.freedesktop"]
        .into_iter()
        .any(|owner| screen_saver_on(&bus, owner))
}

fn screen_saver_on(bus: &Bus, owner: &str) -> bool {
    let name = format!("{owner}.ScreenSaver");
    let path = format!("/{}/ScreenSaver", owner.replace('.', "/"));
    let daemon = Proxy::new(
        bus,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    );
    // Asking a name that nobody has would start a screen saver.
    let running =
        daemon.and_then(|daemon| daemon.call::<_, _, bool>("NameHasOwner", &name.as_str()));
    running.unwrap_or(false)
        && Proxy::new(bus, name.as_str(), path, name.as_str())
            .and_then(|saver| saver.call::<_, _, bool>("GetActive", &()))
            .unwrap_or(false)
}
