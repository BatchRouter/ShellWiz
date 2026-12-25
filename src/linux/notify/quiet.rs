//! Quiet mode: the choices, where they are kept, and whether a pop-up shows.
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{
        Mutex, OnceLock,
        mpsc::{self, Sender},
    },
};

/// Apps that are remembered for the list of exceptions.
const MAX_SEEN: usize = 40;
const DAY: u16 = 24 * 60;
const FILE: &str = "quiet.json";
/// The file of the earlier switch "Do not disturb".
const OLD_MARKER: &str = "do-not-disturb";

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Quiet {
    pub on: bool,
    /// Quiet between `from` and `to`, in minutes after midnight.
    pub schedule: bool,
    pub from: u16,
    pub to: u16,
    pub fullscreen: bool,
    /// Apps that pop up also in quiet mode.
    pub always: Vec<String>,
    /// Apps that have sent something, oldest first.
    pub seen: Vec<String>,
}

impl Default for Quiet {
    fn default() -> Self {
        Self {
            on: false,
            schedule: false,
            from: 22 * 60,
            to: 7 * 60,
            fullscreen: false,
            always: Vec::new(),
            seen: Vec::new(),
        }
    }
}

/// What the decision needs to know about the moment of arrival.
#[derive(Clone, Copy, Default)]
pub struct Moment {
    /// Minutes after midnight.
    pub minute: u16,
    pub fills_screen: bool,
}

/// Whether a notification pops up. Otherwise it only goes into the list.
pub fn shows_banner(now: Moment, quiet: &Quiet, urgency: u8, app: &str) -> bool {
    if urgency >= 2 || quiet.always.iter().any(|name| name == app) {
        return true;
    }
    let timed = quiet.schedule && within(now.minute, quiet.from, quiet.to);
    !(quiet.on || timed || quiet.fullscreen && now.fills_screen)
}

/// The end is not part of the time, and `from` after `to` goes over midnight.
fn within(minute: u16, from: u16, to: u16) -> bool {
    if from <= to {
        (from..to).contains(&minute)
    } else {
        minute >= from || minute < to
    }
}

impl Quiet {
    /// Remembers an app. Returns whether it is new.
    pub fn saw(&mut self, app: &str) -> bool {
        if app.is_empty() || self.seen.iter().any(|name| name == app) {
            return false;
        }
        self.seen.push(app.to_owned());
        if self.seen.len() > MAX_SEEN {
            let oldest = self.seen.iter().position(|n| !self.always.contains(n));
            self.seen.remove(oldest.unwrap_or(0));
        }
        true
    }

    pub fn always_show(&mut self, app: &str, on: bool) {
        self.always.retain(|name| name != app);
        if on {
            self.always.push(app.to_owned());
        }
    }
}

/// The choices kept in this folder.
pub fn read(folder: &Path) -> Quiet {
    let saved = std::fs::read(folder.join(FILE)).ok();
    let mut quiet: Quiet = match saved {
        Some(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        None => Quiet {
            on: folder.join(OLD_MARKER).exists(),
            ..Quiet::default()
        },
    };
    quiet.from %= DAY;
    quiet.to %= DAY;
    quiet.seen.truncate(MAX_SEEN);
    quiet.always.truncate(MAX_SEEN);
    quiet
}

pub fn write(folder: &Path, quiet: &Quiet) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let next = folder.join("quiet.tmp");
    std::fs::write(&next, serde_json::to_vec_pretty(quiet)?)?;
    std::fs::rename(next, folder.join(FILE))
}

static FAILED: Mutex<bool> = Mutex::new(false);

/// A sentence to show when the last choice could not be kept.
pub fn problem() -> Option<&'static str> {
    FAILED
        .lock()
        .is_ok_and(|failed| *failed)
        .then_some("The choice for quiet mode could not be saved.")
}

/// Stores the choices beside the other options, without making anybody wait.
pub fn save(quiet: Quiet) {
    static WRITER: OnceLock<Sender<Quiet>> = OnceLock::new();
    let writer = WRITER.get_or_init(|| {
        let (sender, changes) = mpsc::channel::<Quiet>();
        std::thread::spawn(move || {
            while let Ok(mut quiet) = changes.recv() {
                while let Ok(newer) = changes.try_recv() {
                    quiet = newer;
                }
                let kept = shellwiz::settings_dir().is_some_and(|dir| write(&dir, &quiet).is_ok());
                if let Ok(mut failed) = FAILED.lock() {
                    *failed = !kept;
                }
            }
        });
        sender
    });
    let _ = writer.send(quiet);
}
