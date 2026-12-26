//! The events of the calendar: the person's own calendars where the system
//! keeps them, and the calendar files they chose. Only read, never written,
//! and what is in them never goes into a log.
use crate::civil::DAY;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub mod card;
#[cfg(target_os = "linux")]
mod eds;
mod ics;
pub mod list;
#[cfg(target_os = "linux")]
pub mod remind;
mod rules;

const SETTINGS: &str = "calendar.json";
/// A larger file is not a calendar of a person.
const LARGEST: u64 = 8_000_000;
pub const MOST_FILES: usize = 8;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Event {
    /// What the clock here says, in seconds since 1970.
    pub start: i64,
    pub end: i64,
    pub all_day: bool,
    pub title: String,
    pub color: Option<[u8; 3]>,
}

impl Event {
    /// Whether it is on this day, counted from 1970.
    pub fn on(&self, day: i64) -> bool {
        let last = (self.end - 1).max(self.start);
        (self.start.div_euclid(DAY)..=last.div_euclid(DAY)).contains(&day)
    }
}

/// An event that is about to begin.
#[cfg(target_os = "linux")]
#[derive(Clone, PartialEq, Eq)]
pub struct Soon {
    pub start: i64,
    pub title: String,
}

#[derive(Default)]
pub struct Loaded {
    /// In the order of the clock, whole days first.
    pub events: Vec<Event>,
    /// Whether there is a calendar at all.
    pub any: bool,
    pub problem: Option<&'static str>,
}

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub files: Vec<PathBuf>,
    /// A notification ten minutes before.
    pub remind: bool,
}

fn settings_file() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join(SETTINGS))
}

pub fn settings() -> Settings {
    let bytes = settings_file().and_then(|path| std::fs::read(path).ok());
    let mut settings: Settings = bytes
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    settings.files.truncate(MOST_FILES);
    settings
}

pub fn save(settings: &Settings) -> std::io::Result<()> {
    let path = settings_file().ok_or(std::io::ErrorKind::NotFound)?;
    crate::learned::store(&path, settings)
}

/// The offset of a zone by name, or of this computer's.
fn zones(zone: Option<&str>, utc: i64) -> Option<i64> {
    crate::zones::offset_of(zone, utc)
}

/// The events from the day `first` on, for `count` days. Reads files and asks
/// services, so it is not for the screen.
pub fn load(first: i64, count: i64) -> Loaded {
    let files = from_files(&settings().files, first, count);
    #[cfg(target_os = "linux")]
    let files = match eds::read(first, first + count) {
        Some((calendars, problem)) => {
            let mut events = Vec::new();
            for (color, objects) in &calendars {
                // One object at a time would not know its moved instances.
                let items = objects
                    .iter()
                    .flat_map(|object| ics::read(object))
                    .collect();
                events.extend(rules::expand(items, first, first + count, *color, &zones));
            }
            let kept = Loaded {
                events,
                any: true,
                problem,
            };
            joined(kept, files)
        }
        None => files,
    };
    sorted(files)
}

/// What the system keeps and what the files hold, as one.
#[cfg(any(test, target_os = "linux"))]
fn joined(mut kept: Loaded, files: Loaded) -> Loaded {
    kept.events.extend(files.events);
    kept.any |= files.any;
    kept.problem = kept.problem.or(files.problem);
    kept
}

fn from_files(files: &[PathBuf], first: i64, count: i64) -> Loaded {
    let mut loaded = Loaded {
        any: !files.is_empty(),
        ..Loaded::default()
    };
    for (at, file) in files.iter().enumerate() {
        let small = std::fs::metadata(file).is_ok_and(|about| about.len() <= LARGEST);
        match small.then(|| std::fs::read_to_string(file)) {
            Some(Ok(text)) => {
                let color = Some(COLORS[at % COLORS.len()]);
                let found = rules::expand(ics::read(&text), first, first + count, color, &zones);
                loaded.events.extend(found);
            }
            _ => loaded.problem = Some("A calendar file could not be read."),
        }
    }
    loaded
}

/// Files name no color, so each has one by its place in the list.
const COLORS: [[u8; 3]; 4] = [
    [92, 156, 245],
    [110, 190, 120],
    [230, 160, 80],
    [190, 130, 220],
];

fn sorted(mut loaded: Loaded) -> Loaded {
    loaded
        .events
        .sort_by(|a, b| (!a.all_day, a.start, &a.title).cmp(&(!b.all_day, b.start, &b.title)));
    loaded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_is_on_every_day_it_covers() {
        let event = |start, end| Event {
            start,
            end,
            all_day: false,
            title: String::new(),
            color: None,
        };
        let night = event(23 * 3600, DAY + 3600);
        assert!(night.on(0) && night.on(1) && !night.on(2));
        // One that ends at midnight is not on the next day.
        assert!(!event(DAY - 3600, DAY).on(1));
        assert!(event(5, 5).on(0));
    }

    #[test]
    fn calendars_and_files_are_shown_together() {
        let one = |start, problem| Loaded {
            events: vec![Event {
                start,
                end: start + 60,
                all_day: false,
                title: String::new(),
                color: None,
            }],
            any: true,
            problem,
        };
        let found = sorted(joined(one(500, None), one(100, Some("file"))));
        let starts: Vec<_> = found.events.iter().map(|event| event.start).collect();
        assert_eq!(starts, [100, 500]);
        assert_eq!(found.problem, Some("file"));
        let first = joined(one(1, Some("service")), one(2, Some("file")));
        assert_eq!(first.problem, Some("service"));
        assert!(joined(Loaded::default(), one(1, None)).any);
        assert!(joined(one(1, None), Loaded::default()).any);
        assert!(!joined(Loaded::default(), Loaded::default()).any);
    }

    #[test]
    fn a_file_that_is_gone_is_said_and_the_others_are_read() {
        let folder = std::env::temp_dir().join(format!("shellwiz-ics-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.ics");
        let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:1\nDTSTART;VALUE=DATE:19700102\n\
                    SUMMARY:Day\nEND:VEVENT\nEND:VCALENDAR\n";
        std::fs::write(&file, text).unwrap();
        let loaded = from_files(&[folder.join("none.ics"), file], 0, 10);
        assert_eq!(loaded.events.len(), 1);
        assert!(loaded.any && loaded.problem.is_some());
        assert!(!from_files(&[], 0, 10).any);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
