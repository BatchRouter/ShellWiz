//! What Start shows under the pinned apps: apps that are new and files that
//! were used last.
// Only Linux has a list to read; the rules stay tested everywhere.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]
use crate::catalog::Entry;
#[cfg(any(target_os = "linux", test))]
use crate::catalog::Kind;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// All entries together.
const MOST: usize = 6;
/// New apps leave this much of them to files, if there are files.
const MOST_NEW: usize = 3;
/// How long an app is new.
const NEW_FOR: u64 = 7 * 24 * 3600;
/// More removed entries than this are forgotten, the oldest first.
const MOST_HIDDEN: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::surfaces) struct Recent {
    pub(in crate::surfaces) entry: Entry,
    /// Installed lately, not opened lately.
    pub(in crate::surfaces) new: bool,
    at: u64,
}

impl Recent {
    /// The folder it is in and when it was used, such as "Pictures, 1 hour ago".
    pub(in crate::surfaces) fn note(&self) -> String {
        let when = crate::center::ago(now().saturating_sub(self.at));
        let folder = self.entry.path.parent().and_then(Path::file_name);
        match folder {
            Some(folder) => format!("{}, {when}", folder.to_string_lossy()),
            None => when,
        }
    }
}

/// What somebody took off the list, and when. Used again later, it comes back.
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Hidden(Vec<(PathBuf, u64)>);

impl Hidden {
    fn has(&self, path: &Path, at: u64) -> bool {
        let same = |(hidden, when): &(PathBuf, u64)| hidden == path && at <= *when;
        self.0.iter().any(same)
    }

    fn add(&mut self, path: PathBuf, now: u64) {
        self.0.retain(|(other, _)| *other != path);
        self.0.push((path, now));
        let over = self.0.len().saturating_sub(MOST_HIDDEN);
        self.0.drain(..over);
    }
}

/// New apps first, then files, each with the latest first.
pub(super) fn pick(
    mut apps: Vec<(Entry, u64)>,
    mut files: Vec<(Entry, u64)>,
    hidden: &Hidden,
    now: u64,
) -> Vec<Recent> {
    apps.retain(|(app, at)| now.saturating_sub(*at) < NEW_FOR && !hidden.has(&app.path, *at));
    files.retain(|(file, at)| !hidden.has(&file.path, *at));
    apps.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.label.cmp(&b.0.label)));
    files.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
    let new = apps
        .len()
        .min(MOST_NEW.max(MOST.saturating_sub(files.len())));
    let found = |new| move |(entry, at)| Recent { entry, new, at };
    let apps = apps.into_iter().take(new).map(found(true));
    let files = files.into_iter().take(MOST - new).map(found(false));
    apps.chain(files).collect()
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |passed| passed.as_secs())
}

fn file() -> Option<PathBuf> {
    // Tests must not touch the file of whoever runs them.
    if cfg!(test) {
        return None;
    }
    shellwiz::settings_dir().map(|folder| folder.join("recent-hidden.json"))
}

fn hidden() -> Hidden {
    let bytes = file().and_then(|path| fs::read(path).ok());
    let read = bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok());
    read.unwrap_or_default()
}

/// Takes an entry off the list for good.
pub(super) fn remove(path: PathBuf) -> Result<(), String> {
    let Some(file) = file() else { return Ok(()) };
    let mut hidden = hidden();
    hidden.add(path, now());
    let save = || -> io::Result<()> {
        fs::create_dir_all(file.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        fs::write(&file, serde_json::to_vec(&hidden)?)
    };
    save().map_err(|error| format!("It could not be removed. {error}."))
}

/// Switched off, nothing stays.
pub(crate) fn forget() {
    if let Some(path) = file() {
        let _ = fs::remove_file(path);
    }
}

/// Reads all of it, away from the screen.
#[cfg(target_os = "linux")]
pub(super) fn read(apps: Vec<Entry>) -> Vec<Recent> {
    use shellwiz::catalog;
    let launchers: Vec<_> = apps.iter().map(|app| app.path.clone()).collect();
    let installed = catalog::installed(&launchers)
        .into_iter()
        .filter_map(|(at, path)| Some((apps.iter().find(|app| app.path == path)?.clone(), at)))
        .collect();
    // More than are shown, because some may have been removed from the list.
    let files = catalog::recent_files(MOST + MOST_HIDDEN)
        .into_iter()
        .filter_map(|(at, path)| {
            let kind = if path.is_dir() {
                Kind::Folder
            } else {
                Kind::File
            };
            let label = path.file_name()?.to_string_lossy().into_owned();
            Some((Entry { label, path, kind }, at))
        })
        .collect();
    pick(installed, files, &hidden(), now())
}

/// Other systems have no cheap and honest list of these.
#[cfg(not(target_os = "linux"))]
pub(super) fn read(_apps: Vec<Entry>) -> Vec<Recent> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 100 * NEW_FOR;

    fn made(name: &str, kind: Kind, ago: u64) -> (Entry, u64) {
        let entry = Entry {
            label: name.to_owned(),
            path: std::env::temp_dir().join(name),
            kind,
        };
        (entry, NOW - ago)
    }

    fn app(name: &str, ago: u64) -> (Entry, u64) {
        made(name, Kind::App, ago)
    }

    fn files(count: u64) -> Vec<(Entry, u64)> {
        (0..count)
            .map(|at| made(&format!("f{at}"), Kind::File, 10 * NEW_FOR + at))
            .collect()
    }

    fn names(found: &[Recent]) -> Vec<&str> {
        found.iter().map(|one| one.entry.label.as_str()).collect()
    }

    #[test]
    fn an_app_is_new_for_seven_days() {
        let apps = vec![
            app("old", NEW_FOR),
            app("week", NEW_FOR - 1),
            app("today", 5),
        ];
        let found = pick(apps, files(1), &Hidden::default(), NOW);
        assert_eq!(names(&found), ["today", "week", "f0"]);
        assert_eq!(found.iter().filter(|one| one.new).count(), 2);
    }

    #[test]
    fn six_at_most_and_new_apps_leave_room_for_files() {
        let apps = || (0..9).map(|at| app(&format!("a{at}"), at)).collect();
        let found = pick(apps(), files(9), &Hidden::default(), NOW);
        assert_eq!(names(&found), ["a0", "a1", "a2", "f0", "f1", "f2"]);
        let found = pick(apps(), files(1), &Hidden::default(), NOW);
        assert_eq!(names(&found), ["a0", "a1", "a2", "a3", "a4", "f0"]);
        let found = pick(Vec::new(), files(9), &Hidden::default(), NOW);
        assert_eq!(names(&found), ["f0", "f1", "f2", "f3", "f4", "f5"]);
    }

    #[test]
    fn a_removed_entry_comes_back_only_when_it_is_used_again() {
        let mut hidden = Hidden::default();
        let (file, at) = made("notes", Kind::File, 100);
        hidden.add(file.path.clone(), at + 1);
        let list = |at| pick(Vec::new(), vec![(file.clone(), at)], &hidden, NOW);
        assert!(list(at).is_empty());
        assert_eq!(list(at + 2).len(), 1);
        for number in 0..MOST_HIDDEN {
            hidden.add(number.to_string().into(), 1);
        }
        assert_eq!(hidden.0.len(), MOST_HIDDEN);
        assert!(!hidden.has(&file.path, at));
    }
}
