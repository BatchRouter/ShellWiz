//! Folders of pinned apps. The pinned list itself stays flat, so the taskbar,
//! the search and an older version see every app. A folder only says which of
//! them are shown together, at the place of the first one it names.
use super::Kind;
use crate::catalog::Entry;
use eframe::egui::{Context, Id};
use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::HashSet, path::PathBuf, sync::Arc};

/// What a folder is called until somebody names it.
pub const UNNAMED: &str = "Folder";
const LONGEST_NAME: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    /// As it was typed, which may be nothing.
    pub name: String,
    pub apps: Vec<PathBuf>,
}

impl Folder {
    pub fn title(&self) -> &str {
        match self.name.trim() {
            "" => UNNAMED,
            name => name,
        }
    }
}

/// One change. A folder is known by any app that is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FolderEdit {
    /// The app goes into the folder of `onto`, or makes a new one with it.
    Join {
        app: PathBuf,
        onto: PathBuf,
    },
    TakeOut(PathBuf),
    Rename {
        member: PathBuf,
        name: String,
    },
}

/// One place in the grid of pinned apps, as numbers of pins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cell {
    Pin(usize),
    Folder { folder: usize, pins: Vec<usize> },
}

/// A saved value that cannot be read costs only the folders.
pub fn lenient<'de, D: Deserializer<'de>>(source: D) -> Result<Vec<Folder>, D::Error> {
    let saved = serde_json::Value::deserialize(source)?;
    Ok(Vec::deserialize(saved).unwrap_or_default())
}

fn holding(folders: &[Folder], app: &PathBuf) -> Option<usize> {
    folders.iter().position(|folder| folder.apps.contains(app))
}

/// Drops what is not a pinned app or is named twice, and every folder that has
/// fewer than two apps left.
pub fn normalize(folders: &mut Vec<Folder>, pins: &[Entry]) {
    let apps: HashSet<_> = pins
        .iter()
        .filter(|pin| pin.kind == Kind::App)
        .map(|pin| &pin.path)
        .collect();
    let mut taken = HashSet::new();
    for folder in folders.iter_mut() {
        folder
            .apps
            .retain(|app| apps.contains(app) && taken.insert(app.clone()));
    }
    folders.retain(|folder| folder.apps.len() > 1);
}

/// Changes the folders. When the app that gave a folder its place leaves it,
/// the returned pin has to move in front of the other one, so that the folder
/// stays where it was.
pub fn apply(folders: &mut Vec<Folder>, edit: &FolderEdit) -> Option<(PathBuf, PathBuf)> {
    match edit {
        FolderEdit::Join { app, onto } => {
            let already = holding(folders, onto).is_some_and(|at| folders[at].apps.contains(app));
            if app == onto || already {
                return None;
            }
            let moved = leave(folders, app);
            match holding(folders, onto) {
                Some(at) => folders[at].apps.push(app.clone()),
                None => folders.push(Folder {
                    name: String::new(),
                    apps: vec![onto.clone(), app.clone()],
                }),
            }
            folders.retain(|folder| folder.apps.len() > 1);
            moved
        }
        FolderEdit::TakeOut(app) => {
            let moved = leave(folders, app);
            folders.retain(|folder| folder.apps.len() > 1);
            moved
        }
        FolderEdit::Rename { member, name } => {
            if let Some(at) = holding(folders, member) {
                folders[at].name = name.chars().take(LONGEST_NAME).collect();
            }
            None
        }
    }
}

/// Leaves a folder that may be too small afterwards.
fn leave(folders: &mut [Folder], app: &PathBuf) -> Option<(PathBuf, PathBuf)> {
    let at = holding(folders, app)?;
    let apps = &mut folders[at].apps;
    let first = apps[0] == *app;
    apps.retain(|other| other != app);
    let next = apps.first()?;
    first.then(|| (next.clone(), app.clone()))
}

/// The grid: pins and folders in the order of the pinned list. Folders should
/// have been normalized against the same pins.
pub fn cells(pins: &[Entry], folders: &[Folder]) -> Vec<Cell> {
    let place = |app: &PathBuf| pins.iter().position(|pin| pin.path == *app);
    let members: Vec<Vec<usize>> = folders
        .iter()
        .map(|folder| folder.apps.iter().filter_map(place).collect())
        .collect();
    pins.iter()
        .enumerate()
        .filter_map(|(at, _)| {
            let holds = |found: &Vec<usize>| found.len() > 1 && found.contains(&at);
            match members.iter().position(holds) {
                Some(folder) if members[folder][0] == at => Some(Cell::Folder {
                    folder,
                    pins: members[folder].clone(),
                }),
                Some(_) => None,
                None => Some(Cell::Pin(at)),
            }
        })
        .collect()
}

fn shown_id() -> Id {
    Id::new("pinned folders")
}

fn asked_id() -> Id {
    Id::new("asked folder changes")
}

/// Hands the folders to whatever draws with this context.
pub fn publish(ctx: &Context, folders: Arc<Vec<Folder>>) {
    ctx.data_mut(|data| data.insert_temp(shown_id(), folders));
}

pub fn shown(ctx: &Context) -> Arc<Vec<Folder>> {
    ctx.data(|data| data.get_temp(shown_id()))
        .unwrap_or_default()
}

/// Asks for a change, which the model takes before the next picture.
pub fn ask(ctx: &Context, edit: FolderEdit) {
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Vec<FolderEdit>>(asked_id())
            .push(edit);
    });
    ctx.request_repaint();
}

pub fn asked(ctx: &Context) -> Vec<FolderEdit> {
    ctx.data_mut(|data| data.remove_temp(asked_id()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(name: &str) -> PathBuf {
        std::env::temp_dir().join(name)
    }

    fn pins(names: &[&str]) -> Vec<Entry> {
        let entry = |name: &&str| Entry {
            label: (*name).to_owned(),
            path: path(name),
            kind: if name.starts_with('f') {
                Kind::Folder
            } else {
                Kind::App
            },
        };
        names.iter().map(entry).collect()
    }

    fn folder(apps: &[&str]) -> Folder {
        Folder {
            name: String::new(),
            apps: apps.iter().map(|app| path(app)).collect(),
        }
    }

    fn join(app: &str, onto: &str) -> FolderEdit {
        FolderEdit::Join {
            app: path(app),
            onto: path(onto),
        }
    }

    fn take(app: &str) -> FolderEdit {
        FolderEdit::TakeOut(path(app))
    }

    #[test]
    fn a_folder_is_made_at_the_app_that_was_dropped_on() {
        let mut folders = Vec::new();
        assert_eq!(apply(&mut folders, &join("a", "c")), None);
        assert_eq!(folders, [folder(&["c", "a"])]);
        let grid = cells(&pins(&["a", "b", "c", "d"]), &folders);
        let found = Cell::Folder {
            folder: 0,
            pins: vec![2, 0],
        };
        assert_eq!(grid, [Cell::Pin(1), found, Cell::Pin(3)]);
    }

    #[test]
    fn apps_are_added_and_nothing_is_in_two_folders() {
        let mut folders = vec![folder(&["a", "b"]), folder(&["c", "d", "e"])];
        apply(&mut folders, &join("e", "b"));
        assert_eq!(folders, [folder(&["a", "b", "e"]), folder(&["c", "d"])]);
        // The first app of a folder leaves it, and the other one dissolves.
        let moved = apply(&mut folders, &join("c", "a"));
        assert_eq!(moved, Some((path("d"), path("c"))));
        assert_eq!(folders, [folder(&["a", "b", "e", "c"])]);
        let before = folders.clone();
        for same in [join("a", "a"), join("b", "a")] {
            assert_eq!(apply(&mut folders, &same), None);
        }
        assert_eq!(folders, before);
    }

    #[test]
    fn a_folder_with_one_app_becomes_that_app_again() {
        let mut folders = vec![folder(&["a", "b", "c"])];
        assert_eq!(apply(&mut folders, &take("b")), None);
        assert_eq!(folders, [folder(&["a", "c"])]);
        let moved = apply(&mut folders, &take("a"));
        assert_eq!(moved, Some((path("c"), path("a"))));
        assert!(folders.is_empty());
        assert_eq!(apply(&mut folders, &take("z")), None);
    }

    #[test]
    fn a_name_is_kept_as_typed_and_shown_when_there_is_one() {
        let mut folders = vec![folder(&["a", "b"])];
        assert_eq!(folders[0].title(), "Folder");
        let rename = |name: &str| FolderEdit::Rename {
            member: path("b"),
            name: name.into(),
        };
        apply(&mut folders, &rename("Games "));
        assert_eq!((folders[0].title(), &*folders[0].name), ("Games", "Games "));
        apply(&mut folders, &rename(&"x".repeat(90)));
        assert_eq!(folders[0].name.len(), LONGEST_NAME);
    }

    #[test]
    fn what_is_not_pinned_leaves_the_folders() {
        // One app was unpinned or its saved path could not be used, a folder
        // of files is no app, and one app is named twice.
        let mut folders = vec![
            folder(&["a", "gone", "b"]),
            folder(&["c", "also gone"]),
            folder(&["d", "a", "files"]),
            folder(&["d", "e"]),
        ];
        normalize(&mut folders, &pins(&["a", "b", "c", "d", "e", "files"]));
        assert_eq!(folders, [folder(&["a", "b"])]);
    }

    #[test]
    fn folders_that_cannot_be_read_are_none() {
        #[derive(Deserialize)]
        struct Saved {
            #[serde(default, deserialize_with = "lenient")]
            folders: Vec<Folder>,
        }
        for text in ["{}", r#"{"folders":7}"#, r#"{"folders":[{"name":1}]}"#] {
            let saved: Saved = serde_json::from_str(text).expect(text);
            assert!(saved.folders.is_empty());
        }
    }

    #[test]
    fn what_is_asked_is_taken_once() {
        let ctx = Context::default();
        ask(&ctx, take("a"));
        ask(&ctx, take("b"));
        assert_eq!(asked(&ctx), [take("a"), take("b")]);
        assert!(asked(&ctx).is_empty());
    }
}
