//! The switches of the quick panel. A thread reads them while the panel is
//! open, so nothing waits for the system while drawing.
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use eframe::egui::Context;
use wiz_ui::Icon;

mod store;
use store::Layout;
mod view;

#[cfg_attr(target_os = "linux", path = "../linux/panels/tiles.rs")]
mod native;

/// How often the switches are read while the panel is open.
const EVERY: Duration = Duration::from_millis(1500);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Wifi,
    Bluetooth,
    NightLight,
    Quiet,
    Airplane,
    Power,
    KeyboardLight,
    Hotspot,
}

impl Kind {
    pub const ALL: [Self; 8] = [
        Self::Wifi,
        Self::Bluetooth,
        Self::NightLight,
        Self::Quiet,
        Self::Airplane,
        Self::Power,
        Self::KeyboardLight,
        Self::Hotspot,
    ];

    /// The name in the stored file. It never changes.
    fn key(self) -> &'static str {
        match self {
            Self::Wifi => "wifi",
            Self::Bluetooth => "bluetooth",
            Self::NightLight => "night-light",
            Self::Quiet => "quiet",
            Self::Airplane => "airplane",
            Self::Power => "power",
            Self::KeyboardLight => "keyboard-light",
            Self::Hotspot => "hotspot",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Wifi => "Wi-Fi",
            Self::Bluetooth => "Bluetooth",
            Self::NightLight => "Night light",
            Self::Quiet => "Quiet mode",
            Self::Airplane => "Airplane mode",
            Self::Power => "Power mode",
            Self::KeyboardLight => "Keyboard light",
            Self::Hotspot => "Hotspot",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Wifi => Icon::Wifi,
            Self::Bluetooth => Icon::Bluetooth,
            Self::NightLight => Icon::Moon,
            Self::Quiet => Icon::Quiet,
            Self::Airplane => Icon::Airplane,
            Self::Power => Icon::Bolt,
            Self::KeyboardLight => Icon::Keyboard,
            Self::Hotspot => Icon::Hotspot,
        }
    }

    /// The settings page that a click on the row opens.
    fn page(self) -> &'static str {
        match self {
            Self::Wifi | Self::Airplane | Self::Hotspot => "network",
            Self::Bluetooth => "bluetooth",
            Self::NightLight => "display",
            Self::Quiet => "notifications",
            Self::Power => "power",
            Self::KeyboardLight => "keyboard",
        }
    }
}

/// What a tile shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    pub on: bool,
    pub label: &'static str,
}

impl State {
    /// The quieter line under the name: what it is set to, or on or off.
    fn line(self, kind: Kind) -> &'static str {
        match (self.label == kind.name(), self.on) {
            (false, _) => self.label,
            (true, true) => "On",
            (true, false) => "Off",
        }
    }
}

/// What the system says now, and what one press asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    pub now: State,
    pub next: State,
}

impl Read {
    /// A plain switch.
    pub fn switch(kind: Kind, on: bool) -> Self {
        let state = |on| State {
            on,
            label: kind.name(),
        };
        Self {
            now: state(on),
            next: state(!on),
        }
    }
}

#[derive(Default)]
struct Shared {
    /// Only what this computer can do.
    reads: HashMap<Kind, Read>,
    /// What was asked for and is not answered yet.
    pending: HashMap<Kind, State>,
    notice: Option<String>,
    layout: Layout,
    /// Counts changes, so a read that started earlier is not used.
    changes: u64,
}

impl Shared {
    fn shown(&self, kind: Kind) -> Option<State> {
        let read = self.reads.get(&kind)?;
        Some(self.pending.get(&kind).copied().unwrap_or(read.now))
    }

    /// The new state shows at once. `None` while the last press still works.
    fn press(&mut self, kind: Kind) -> Option<State> {
        if self.pending.contains_key(&kind) {
            return None;
        }
        let next = self.reads.get(&kind)?.next;
        self.pending.insert(kind, next);
        self.notice = None;
        self.changes += 1;
        Some(next)
    }

    /// `now` is read after the change, so the tile shows the true state.
    fn done(&mut self, kind: Kind, result: Result<(), String>, now: Option<Read>) {
        self.pending.remove(&kind);
        self.notice = result.err();
        match now {
            Some(read) => self.reads.insert(kind, read),
            None => self.reads.remove(&kind),
        };
        self.changes += 1;
    }

    /// Returns whether anything to draw changed.
    fn refresh(&mut self, since: u64, reads: HashMap<Kind, Read>) -> bool {
        if since != self.changes || reads == self.reads {
            return false;
        }
        self.reads = reads;
        true
    }

    fn can(&self) -> impl Fn(Kind) -> bool + '_ {
        |kind| self.reads.contains_key(&kind)
    }
}

enum Request {
    Open(bool),
    Save(Layout),
}

#[derive(Default)]
pub struct Tiles {
    shared: Arc<Mutex<Shared>>,
    requests: Option<Sender<Request>>,
    open: bool,
    pub editing: bool,
    /// The tile that is being dragged.
    dragged: Option<Kind>,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|error| error.into_inner())
}

impl Tiles {
    /// Reads the switches once, so the first opening has them.
    pub fn start(&mut self, ctx: &Context) {
        // Tests draw the panel without asking this computer anything.
        if cfg!(test) || self.requests.is_some() {
            return;
        }
        let (sender, requests) = mpsc::channel();
        let shared = self.shared.clone();
        let ctx = ctx.clone();
        thread::spawn(move || work(&shared, &requests, &ctx));
        self.requests = Some(sender);
    }

    pub fn set_open(&mut self, open: bool) {
        if !open {
            self.editing = false;
            self.dragged = None;
            lock(&self.shared).notice = None;
        }
        if self.open != open {
            self.open = open;
            self.send(Request::Open(open));
        }
    }

    pub fn any(&self) -> bool {
        !lock(&self.shared).reads.is_empty()
    }

    /// Why the last change was not made.
    pub fn notice(&self) -> Option<String> {
        lock(&self.shared).notice.clone()
    }

    fn send(&self, request: Request) {
        if let Some(requests) = &self.requests {
            let _ = requests.send(request);
        }
    }

    fn press(&self, ctx: &Context, kind: Kind) {
        let Some(next) = lock(&self.shared).press(kind) else {
            return;
        };
        let shared = self.shared.clone();
        let ctx = ctx.clone();
        // A change can wait for a password, so reading goes on beside it.
        thread::spawn(move || {
            let result = native::set(kind, next);
            let now = native::read().remove(&kind);
            lock(&shared).done(kind, result, now);
            ctx.request_repaint();
        });
    }

    fn edit_layout(&self, change: impl FnOnce(&mut Layout, &dyn Fn(Kind) -> bool)) {
        let mut shared = lock(&self.shared);
        let mut layout = shared.layout.clone();
        change(&mut layout, &shared.can());
        if layout != shared.layout {
            shared.layout = layout.clone();
            self.send(Request::Save(layout));
        }
    }
}

fn work(shared: &Mutex<Shared>, requests: &Receiver<Request>, ctx: &Context) {
    let path = store::path();
    if let Some(path) = &path {
        lock(shared).layout = Layout::load(path);
    }
    let mut open = false;
    let mut read = true;
    loop {
        if read {
            let since = lock(shared).changes;
            let reads = native::read();
            if lock(shared).refresh(since, reads) {
                ctx.request_repaint();
            }
        }
        let request = if open {
            requests.recv_timeout(EVERY)
        } else {
            requests.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        read = match request {
            Ok(Request::Open(now)) => {
                open = now;
                now
            }
            Ok(Request::Save(layout)) => {
                if let Some(path) = &path
                    && layout.store(path).is_err()
                {
                    lock(shared).notice = Some("The order of the tiles could not be saved.".into());
                    ctx.request_repaint();
                }
                false
            }
            Err(RecvTimeoutError::Timeout) => true,
            Err(RecvTimeoutError::Disconnected) => break,
        };
    }
}

#[cfg(test)]
mod tests;
