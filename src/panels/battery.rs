//! Every battery the system knows, and the power mode.
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use eframe::egui::Context;
use wiz_ui::Icon;

#[cfg_attr(target_os = "linux", path = "../linux/panels/battery.rs")]
mod native;
mod view;

/// Charge changes slowly.
const EVERY: Duration = Duration::from_secs(5);
/// The first look at the apps only starts the count, so the next comes soon.
const SOON: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub icon: Icon,
    /// As the system says it, rounded.
    pub percent: u8,
    /// What it does now and for how long, or nothing.
    pub state: String,
}

/// An app and its part of what the processor can do.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct Busy {
    pub name: String,
    pub percent: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    /// The computer's own come first.
    pub devices: Vec<Device>,
    /// The power modes to choose from. Empty when there is no choice.
    pub modes: Vec<&'static str>,
    pub mode: &'static str,
}

#[derive(Default)]
struct Shared {
    read: Read,
    /// The busiest apps, once they were counted.
    busy: Option<Vec<Busy>>,
    wanted: Option<&'static str>,
    notice: Option<String>,
}

impl Shared {
    fn mode(&self) -> &'static str {
        self.wanted.unwrap_or(self.read.mode)
    }

    fn choose(&mut self, mode: &'static str) {
        self.wanted = Some(mode);
        self.notice = None;
    }

    /// `read` was made after the change, so it shows the truth.
    fn done(&mut self, result: Result<(), ()>, read: Read) {
        self.wanted = None;
        self.notice = result
            .err()
            .map(|()| "The power mode could not be changed.".into());
        self.read = read;
    }
}

enum Request {
    Open(bool),
    Mode(&'static str),
}

#[derive(Default)]
pub struct Battery {
    shared: Arc<Mutex<Shared>>,
    requests: Option<Sender<Request>>,
    open: bool,
    /// The battery view is shown instead of the switches.
    pub viewing: bool,
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|error| error.into_inner())
}

impl Battery {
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
            self.viewing = false;
            lock(&self.shared).notice = None;
        }
        if self.open != open {
            self.open = open;
            self.send(Request::Open(open));
        }
    }

    /// Whether there is a battery to look at.
    pub fn any(&self) -> bool {
        !lock(&self.shared).read.devices.is_empty()
    }

    fn send(&self, request: Request) {
        if let Some(requests) = &self.requests {
            let _ = requests.send(request);
        }
    }
}

fn work(shared: &Mutex<Shared>, requests: &Receiver<Request>, ctx: &Context) {
    let mut open = false;
    let mut watch = native::Watch::default();
    let mut counting = false;
    let publish = |read: Read| {
        let mut shared = lock(shared);
        if shared.read != read {
            shared.read = read;
            ctx.request_repaint();
        }
    };
    publish(native::read());
    loop {
        let request = if open {
            requests.recv_timeout(if counting { SOON } else { EVERY })
        } else {
            requests.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match request {
            Ok(Request::Open(now)) => open = now,
            Ok(Request::Mode(mode)) => {
                let result = native::set_mode(mode);
                lock(shared).done(result, native::read());
                ctx.request_repaint();
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if open {
            publish(native::read());
            // Without a battery nobody sees them.
            if lock(shared).read.devices.is_empty() {
                continue;
            }
            let busy = watch.look();
            counting = busy.is_none() && !counting;
            let mut shared = lock(shared);
            if shared.busy != busy {
                shared.busy = busy;
                ctx.request_repaint();
            }
        } else {
            // What was busy in between is old news.
            watch = native::Watch::default();
            lock(shared).busy = None;
            counting = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refused_mode_goes_back_with_a_sentence() {
        let read = Read {
            mode: "Balanced",
            ..Default::default()
        };
        let mut shared = Shared {
            read: read.clone(),
            ..Default::default()
        };
        shared.choose("Performance");
        assert_eq!(shared.mode(), "Performance");
        shared.done(Err(()), read);
        assert_eq!(shared.mode(), "Balanced");
        assert!(shared.notice.is_some());
    }

    #[test]
    fn without_a_battery_there_is_nothing_to_open() {
        let battery = Battery::default();
        assert!(!battery.any());
        lock(&battery.shared).read.devices.push(Device {
            name: "Mouse".into(),
            icon: Icon::Battery,
            percent: 40,
            state: String::new(),
        });
        assert!(battery.any());
    }
}
