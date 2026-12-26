//! What a person chooses for a word, counted only on this computer. Counts
//! fade, so that an old habit gives way to a new one.
use crate::Action;
use eframe::egui::Context;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

pub mod rules;

/// Only where the Privacy page can switch it off again.
pub const AVAILABLE: bool = cfg!(target_os = "linux");
/// After this long a count is worth half.
const HALF_LIFE: f64 = 30.0 * 24.0 * 3600.0;
const MOST: usize = 500;
/// Longer texts are not words somebody types again.
const LONGEST: usize = 64;

#[derive(Clone, Serialize, Deserialize)]
struct Choice {
    word: String,
    key: String,
    count: f64,
    at: u64,
}

impl Choice {
    fn weight(&self, now: u64) -> f64 {
        self.count * 0.5_f64.powf(now.saturating_sub(self.at) as f64 / HALF_LIFE)
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Learned(Vec<Choice>);

impl Learned {
    fn add(&mut self, word: &str, key: &str, now: u64) {
        let same = |choice: &&mut Choice| choice.word == word && choice.key == key;
        if let Some(choice) = self.0.iter_mut().find(same) {
            choice.count = choice.weight(now) + 1.0;
            choice.at = now;
            return;
        }
        if self.0.len() >= MOST {
            self.0
                .sort_by(|a, b| b.weight(now).total_cmp(&a.weight(now)));
            self.0.truncate(MOST - 1);
        }
        self.0.push(Choice {
            word: word.to_owned(),
            key: key.to_owned(),
            count: 1.0,
            at: now,
        });
    }

    /// How much each thing was chosen for this word.
    fn known(&self, word: &str, now: u64) -> Vec<(String, f64)> {
        self.0
            .iter()
            .filter(|choice| choice.word == word)
            .map(|choice| (choice.key.clone(), choice.weight(now)))
            .collect()
    }
}

/// The word as it is counted.
pub fn word(query: &str) -> Option<String> {
    let word = query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    (!word.is_empty() && word.chars().count() <= LONGEST).then_some(word)
}

/// What a result is counted as. None for what must not move up, such as
/// ending the session.
pub fn key(action: &Action) -> Option<String> {
    match action {
        Action::Launch(entry) => Some(entry.path.display().to_string()),
        Action::Copy(_) | Action::Light(_) | Action::Task(_) | Action::Pin(_) | Action::Dismiss => {
            None
        }
        #[cfg(any(windows, target_os = "linux"))]
        Action::Uninstall(_) => None,
        #[cfg(windows)]
        Action::OpenAsAdmin(_) => None,
        #[cfg(not(windows))]
        Action::Power(_) | Action::PowerMenu => None,
        other => Some(format!("{other:?}")),
    }
}

static KNOWN: Mutex<Learned> = Mutex::new(Learned(Vec::new()));
/// One change of the file at a time.
static WRITING: Mutex<()> = Mutex::new(());

fn file() -> Option<PathBuf> {
    // Tests must not touch the file of whoever runs them.
    if cfg!(test) || !AVAILABLE {
        return None;
    }
    shellwiz::settings_dir().map(|folder| folder.join("search-learned.json"))
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |passed| passed.as_secs())
}

fn load(path: &Path) -> Learned {
    let bytes = fs::read(path).unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

pub(crate) fn store<T: Serialize>(path: &Path, saved: &T) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let new = path.with_extension(format!("{}.tmp", std::process::id()));
    let done = write(&new, &serde_json::to_vec(saved)?).and_then(|()| fs::rename(&new, path));
    if done.is_err() {
        let _ = fs::remove_file(new);
    }
    done
}

/// Only its owner can read what was typed.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(bytes)
}

fn remember(learned: Learned) {
    if let Ok(mut known) = KNOWN.lock() {
        *known = learned;
    }
}

/// Reads the file again, away from the screen. Switched off, it goes.
pub fn refresh(on: bool, ctx: &Context) {
    let Some(path) = file() else { return };
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        if on {
            remember(load(&path));
        } else {
            let _ = forget();
        }
        ctx.request_repaint();
    });
}

/// Counts what was chosen for what was typed.
pub fn record(on: bool, query: &str, action: &Action) {
    let (true, Some(path), Some(word), Some(key)) = (on, file(), word(query), key(action)) else {
        return;
    };
    std::thread::spawn(move || {
        let Ok(_one) = WRITING.lock() else { return };
        let mut learned = load(&path);
        learned.add(&word, &key, now());
        // A count that cannot be saved costs nothing but the habit.
        if store(&path, &learned).is_ok() {
            remember(learned);
        }
    });
}

/// Removes everything that was counted.
pub fn forget() -> Result<(), String> {
    remember(Learned::default());
    let Some(path) = file() else { return Ok(()) };
    let _one = WRITING.lock();
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(format!("What you chose could not be removed. {error}."))
        }
        _ => Ok(()),
    }
}

/// How much each thing was chosen for this query.
pub fn known(query: &str) -> Vec<(String, f64)> {
    let Some(word) = word(query) else {
        return Vec::new();
    };
    KNOWN
        .lock()
        .map(|known| known.known(&word, now()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONTH: u64 = HALF_LIFE as u64;

    #[test]
    fn a_count_is_halved_every_thirty_days() {
        let mut learned = Learned::default();
        learned.add("te", "old", 0);
        learned.add("te", "old", 0);
        learned.add("te", "old", 0);
        assert_eq!(learned.known("te", MONTH), [("old".to_owned(), 1.5)]);
        // Two recent choices now beat three from long ago.
        learned.add("te", "new", 2 * MONTH);
        learned.add("te", "new", 2 * MONTH);
        let weights = learned.known("te", 2 * MONTH);
        assert_eq!(weights, [("old".to_owned(), 0.75), ("new".to_owned(), 2.0)]);
        assert!(learned.known("t", 0).is_empty());
    }

    #[test]
    fn the_weakest_goes_when_there_is_no_room() {
        let mut learned = Learned::default();
        learned.add("weak", "a", 0);
        for number in 1..MOST {
            learned.add(&number.to_string(), "b", MONTH);
        }
        learned.add("one more", "c", MONTH);
        assert_eq!(learned.0.len(), MOST);
        assert!(learned.known("weak", MONTH).is_empty());
        assert_eq!(learned.known("one more", MONTH).len(), 1);
    }

    #[test]
    fn what_is_counted() {
        assert_eq!(word("  Night   Light ").as_deref(), Some("night light"));
        assert_eq!(word("   "), None);
        assert_eq!(word(&"a".repeat(LONGEST + 1)), None);
        assert_eq!(key(&Action::Copy("12".into())), None);
        assert_eq!(key(&Action::Mute).as_deref(), Some("Mute"));
        #[cfg(not(windows))]
        assert_eq!(key(&Action::Power(crate::power_menu::Power::Restart)), None);
    }

    #[test]
    fn what_is_saved_comes_back_and_nonsense_is_nothing() {
        let folder = std::env::temp_dir().join(format!("shellwiz-learned-{}", std::process::id()));
        let path = folder.join("search-learned.json");
        let mut learned = Learned::default();
        learned.add("a", "b", 5);
        store(&path, &learned).expect("saved");
        assert_eq!(load(&path).known("a", 5), [("b".to_owned(), 1.0)]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).expect("file").permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        fs::write(&path, "not json").expect("written");
        assert!(load(&path).0.is_empty());
        fs::remove_dir_all(folder).expect("removed");
    }
}
