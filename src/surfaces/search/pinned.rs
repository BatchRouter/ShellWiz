//! The grid of pinned apps with its folders, and what the menu of a pinned one
//! offers.
use super::super::*;
use super::extra::{Do, Extra};
use super::state::{FolderTile, Found, Shows};
use crate::model::folders::{self, Cell, Folder, FolderEdit};
use std::path::PathBuf;

fn tile(folder: &Folder, pins: &[Entry]) -> FolderTile {
    let pin = |app: &PathBuf| pins.iter().find(|pin| pin.path == *app).cloned();
    FolderTile {
        name: folder.name.clone(),
        title: folder.title().to_owned(),
        apps: folder.apps.iter().filter_map(pin).collect(),
    }
}

/// The folders as they stand in the grid, and the open one.
pub(super) fn grid(found: &mut Found, pins: &[Entry], folders: &[Folder], open: &Option<PathBuf>) {
    let mut folders = folders.to_vec();
    folders::normalize(&mut folders, pins);
    if folders.is_empty() {
        return;
    }
    if let Some(member) = open {
        let holds = |folder: &&Folder| folder.apps.contains(member);
        found.open = folders.iter().find(holds).map(|folder| tile(folder, pins));
    }
    found.cells = Some(folders::cells(pins, &folders));
    found.folders = folders.iter().map(|folder| tile(folder, pins)).collect();
}

fn holding<'a>(entry: &Entry, folders: &'a [Folder]) -> Option<&'a Folder> {
    folders
        .iter()
        .find(|folder| folder.apps.contains(&entry.path))
}

/// Every folder it is not in, and every loose app to make a new one with.
pub(super) fn choose(entry: &Entry, pins: &[Entry], folders: &[Folder]) -> Vec<Extra> {
    let join = |onto: &PathBuf| {
        let app = entry.path.clone();
        let onto = onto.clone();
        Do::Folder(FolderEdit::Join { app, onto })
    };
    let others = folders
        .iter()
        .filter(|folder| !folder.apps.contains(&entry.path));
    let mut rows: Vec<_> = others
        .map(|folder| {
            let names: Vec<_> = tile(folder, pins)
                .apps
                .iter()
                .map(|a| a.label.clone())
                .collect();
            let title = format!("Put in “{}”", folder.title());
            Extra::new(Icon::Folder, title, names.join(", "), join(&folder.apps[0]))
        })
        .collect();
    let loose = pins.iter().filter(|pin| {
        pin.kind == Kind::App && pin.path != entry.path && holding(pin, folders).is_none()
    });
    rows.extend(loose.map(|other| {
        let title = format!("New folder with {}", other.label);
        Extra::new(Icon::Grid, title, "", join(&other.path))
    }));
    rows.push(Extra::new(Icon::Back, "Back", "", Do::Back));
    rows
}

pub(super) fn actions(entry: &Entry, pins: &[Entry], folders: &[Folder]) -> Vec<Extra> {
    let open = Do::Open(entry.clone());
    let mut rows = vec![Extra::new(Icon::Forward, "Open", entry.label.clone(), open)];
    if entry.kind == Kind::App {
        // Without another folder or loose app there is nothing to choose.
        if choose(entry, pins, folders).len() > 1 {
            let does = Do::Show(Shows::Choose(entry.clone()));
            rows.push(Extra::new(Icon::Folder, "Put in a folder", "", does));
        }
        if holding(entry, folders).is_some() {
            let does = Do::Folder(FolderEdit::TakeOut(entry.path.clone()));
            rows.push(Extra::new(Icon::Back, "Take out of the folder", "", does));
        }
    }
    let does = Do::Action(Action::Pin(entry.clone()));
    rows.push(Extra::new(Icon::Close, "Unpin from Start", "", does));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_pinned_app_offers_follows_its_folder() {
        let pins: Vec<_> = ["a", "b", "c", "d"]
            .map(|name| Entry {
                label: name.to_uppercase(),
                path: std::env::temp_dir().join(name),
                kind: Kind::App,
            })
            .into();
        let folders = [Folder {
            name: "Work".into(),
            apps: vec![pins[0].path.clone(), pins[1].path.clone()],
        }];
        let titles = |rows: Vec<Extra>| rows.into_iter().map(|row| row.title).collect::<Vec<_>>();
        assert_eq!(
            titles(actions(&pins[0], &pins, &folders)),
            [
                "Open",
                "Put in a folder",
                "Take out of the folder",
                "Unpin from Start"
            ]
        );
        assert_eq!(
            titles(choose(&pins[2], &pins, &folders)),
            ["Put in “Work”", "New folder with D", "Back"]
        );
        assert_eq!(
            titles(actions(&pins[0], &pins[..1], &[])),
            ["Open", "Unpin from Start"]
        );
        let mut found = Found::default();
        grid(&mut found, &pins, &folders, &Some(pins[1].path.clone()));
        assert_eq!(found.open.map(|open| open.apps.len()), Some(2));
        assert_eq!(found.cells.map(|cells| cells.len()), Some(3));
    }
}
