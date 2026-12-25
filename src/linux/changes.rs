//! Waits until the open windows change, so the taskbar follows at once.
use crate::wm::x11::{Server, forget_icon};
use std::{
    collections::HashSet,
    os::fd::AsRawFd,
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt, EventMask, Window},
    },
};

/// Changes often come together, such as a new window and its focus.
const SETTLE: Duration = Duration::from_millis(30);
/// Some apps change their title many times a second.
const TITLE: Duration = Duration::from_millis(500);
/// Everything else is announced, so this only has to catch what was missed.
const IDLE: Duration = Duration::from_secs(3);
const WITHOUT_EVENTS: Duration = Duration::from_millis(850);

pub struct Changes {
    /// A connection of its own, so that nobody else waits for its events.
    server: Option<Server>,
    watched: HashSet<Window>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A window came, went, got the focus or was minimized.
    Now,
    /// A window got another title or icon.
    Soon,
    Nothing,
}

impl Changes {
    pub fn new() -> Self {
        let mut changes = Self {
            server: Server::connect().ok(),
            watched: HashSet::new(),
        };
        changes.watch();
        changes
    }

    /// Returns when it is time to look at the windows again.
    pub fn wait(&mut self, _session: bool) {
        if let Some(ours) = crate::wm::ours::get() {
            if !ours.wait(IDLE) {
                thread::sleep(WITHOUT_EVENTS);
            }
            return;
        }
        if self.server.is_none() {
            return thread::sleep(WITHOUT_EVENTS);
        }
        let mut end = Instant::now() + IDLE;
        loop {
            match self.pending() {
                None => {
                    // The screen is gone, or about to be.
                    self.server = None;
                    return thread::sleep(WITHOUT_EVENTS);
                }
                Some(Kind::Now) => {
                    thread::sleep(SETTLE);
                    let _ = self.pending();
                    break;
                }
                Some(Kind::Soon) => end = end.min(Instant::now() + TITLE),
                Some(Kind::Nothing) => {}
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            self.sleep(left);
        }
        // Windows that are new are watched before they are read.
        self.watch();
    }

    /// The most urgent of the changes that have arrived. `None` without a connection.
    fn pending(&self) -> Option<Kind> {
        let server = self.server.as_ref()?;
        let mut found = Kind::Nothing;
        while let Some(event) = server.connection.poll_for_event().ok()? {
            let Event::PropertyNotify(change) = event else {
                continue;
            };
            if change.atom == server.atoms._NET_WM_ICON {
                forget_icon(change.window as isize);
            }
            let kind = server.kind(change.window == server.root, change.atom);
            if kind == Kind::Now || found == Kind::Nothing {
                found = kind;
            }
        }
        Some(found)
    }

    fn sleep(&self, longest: Duration) {
        let Some(server) = &self.server else {
            return;
        };
        let mut wait = libc::pollfd {
            fd: server.connection.stream().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // One more millisecond, so that it does not wake up just too early.
        let longest = longest.as_millis() as i32 + 1;
        unsafe { libc::poll(&raw mut wait, 1, longest) };
    }

    fn watch(&mut self) {
        let Some(server) = &self.server else {
            return;
        };
        let atoms = &server.atoms;
        let mut windows: HashSet<_> = server
            .numbers(server.root, atoms._NET_CLIENT_LIST, 4096)
            .into_iter()
            .collect();
        windows.insert(server.root);
        let events = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        for window in windows.difference(&self.watched) {
            // A window that has just closed is not worth an error.
            if let Ok(cookie) = server.connection.change_window_attributes(*window, &events) {
                cookie.ignore_error();
            }
        }
        let _ = server.connection.flush();
        self.watched = windows;
    }
}

impl Server {
    fn kind(&self, root: bool, property: u32) -> Kind {
        let atoms = &self.atoms;
        let title = [
            atoms._NET_WM_NAME,
            atoms._NET_WM_ICON,
            AtomEnum::WM_NAME.into(),
        ];
        if root {
            if [atoms._NET_CLIENT_LIST, atoms._NET_ACTIVE_WINDOW].contains(&property) {
                Kind::Now
            } else {
                Kind::Nothing
            }
        } else if property == atoms._NET_WM_STATE {
            Kind::Now
        } else if title.contains(&property) || property == u32::from(AtomEnum::WM_CLASS) {
            Kind::Soon
        } else {
            Kind::Nothing
        }
    }
}
