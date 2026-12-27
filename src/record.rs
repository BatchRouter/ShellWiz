//! Recording the screen: what was chosen, how the recorder is asked for it, and
//! when it ends by itself. Only decisions; the system is in `linux/record.rs`.

use serde::{Deserialize, Serialize};
use std::{path::Path, time::Duration};

mod arguments;
#[path = "linux/record.rs"]
mod native;

pub use arguments::{Picture, Request, arguments, missing};
pub use native::{ask_start, counting, recording, run, stop, unable, watch};

/// Pictures in a second.
pub const RATE: u32 = 15;
/// With less room than this nothing is recorded.
pub const LEAST_FREE: u64 = 1_000_000_000;

/// Left, top, right and bottom in the units that windows are placed in.
pub type Area = [i32; 4];

/// What is recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Target {
    Screen(Area),
    Area(Area),
    Window { id: isize, area: Area },
}

impl Target {
    pub fn area(self) -> Area {
        match self {
            Self::Screen(area) | Self::Area(area) | Self::Window { area, .. } => area,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub target: Target,
    pub sound: bool,
    pub microphone: bool,
    pub pointer: bool,
}

/// What is chosen the next time. The microphone is never among it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// 0 for an area, 1 for a window and 2 for a screen.
    pub kind: u8,
    pub sound: bool,
    pub pointer: bool,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            kind: 0,
            sound: false,
            pointer: true,
        }
    }
}

fn kept_file() -> Option<std::path::PathBuf> {
    Some(shellwiz::settings_dir()?.join("recording.json"))
}

impl Kept {
    pub fn read(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    pub fn load() -> Self {
        let text = kept_file().and_then(|file| std::fs::read_to_string(file).ok());
        Self::read(&text.unwrap_or_default())
    }

    pub fn save(self) {
        let Some(file) = kept_file() else { return };
        let written = serde_json::to_vec(&self)
            .map_err(std::io::Error::other)
            .and_then(|text| {
                if let Some(folder) = file.parent() {
                    std::fs::create_dir_all(folder)?;
                }
                std::fs::write(&file, text)
            });
        if let Err(error) = written {
            crate::log(&format!("The choices for recording were not kept: {error}"));
        }
    }
}

/// A file name that says when. `never_over` numbers a taken one.
pub fn name(time: shellwiz::LocalTime) -> String {
    let shellwiz::LocalTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
        ..
    } = time;
    format!("Recording {year}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}.webm")
}

/// `0:05`, `12:34` or `1:02:03`.
pub fn time_text(passed: Duration) -> String {
    let all = passed.as_secs();
    let (hours, minutes, seconds) = (all / 3600, all / 60 % 60, all % 60);
    if hours == 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{hours}:{minutes:02}:{seconds:02}")
    }
}

/// Why a recording ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The sign or the key.
    Asked,
    Desktop,
    Full,
    Screen,
    Window,
    Locked,
    Sleep,
    Session,
    /// The recorder ended on its own.
    Failed,
}

impl Why {
    const ALL: [(Self, &'static str, &'static str); 9] = [
        (Self::Asked, "asked", "The recording is saved."),
        (
            Self::Desktop,
            "desktop",
            "Recording stopped because the desktop closed.",
        ),
        (
            Self::Full,
            "full",
            "Recording stopped because less than 1 GB is free.",
        ),
        (
            Self::Screen,
            "screen",
            "Recording stopped because the screen changed its size.",
        ),
        (
            Self::Window,
            "window",
            "Recording stopped because the window was closed or changed its size.",
        ),
        (
            Self::Locked,
            "locked",
            "Recording stopped because the screen was locked.",
        ),
        (
            Self::Sleep,
            "sleep",
            "Recording stopped because the computer went to sleep.",
        ),
        (
            Self::Session,
            "session",
            "Recording stopped because you are signing out or shutting down.",
        ),
        (
            Self::Failed,
            "failed",
            "Recording stopped because the recorder ended.",
        ),
    ];

    fn entry(self) -> (Self, &'static str, &'static str) {
        let mut all = Self::ALL.into_iter();
        all.find(|(why, ..)| *why == self).unwrap_or(Self::ALL[0])
    }

    pub fn word(self) -> &'static str {
        self.entry().1
    }

    pub fn sentence(self) -> &'static str {
        self.entry().2
    }

    pub fn of(word: &str) -> Option<Self> {
        let mut all = Self::ALL.into_iter();
        all.find(|(_, known, _)| *known == word)
            .map(|(why, ..)| why)
    }
}

/// What is looked at now and then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// `None` when nothing could say.
    pub free: Option<u64>,
    pub screens: Vec<Area>,
    /// Width and height of the recorded window; `None` when it is gone.
    pub window: Option<[i32; 2]>,
    pub locked: bool,
}

/// Whether it has to end, given how it was at the start.
pub fn ends(target: Target, start: &Facts, now: &Facts) -> Option<Why> {
    if now.locked {
        Some(Why::Locked)
    } else if now.free.is_some_and(|free| free < LEAST_FREE) {
        Some(Why::Full)
    } else if now.screens != start.screens {
        Some(Why::Screen)
    } else if matches!(target, Target::Window { .. }) && now.window != start.window {
        Some(Why::Window)
    } else {
        None
    }
}

/// The reserved file may be given up when nothing got into it.
pub fn worth_keeping(file: &Path) -> bool {
    std::fs::metadata(file).is_ok_and(|known| known.len() > 0)
}

#[cfg(test)]
mod tests;
