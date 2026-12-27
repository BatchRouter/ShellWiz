//! Rows that do something at once or ask first: the dark look, the Trash, what
//! can be done with a result and the questions before ending a program.
use super::super::*;
use super::extra::{Do, Extra};
use super::programs::Program;
use crate::learned::rules::{Change, Kept, Rules};

/// Whether what was typed means the thing with these words. One of the typed
/// words has to be a good part of a main word.
pub(super) fn means(query: &str, main: &[&str], more: &str) -> bool {
    let query = query.trim().to_lowercase();
    let terms: Vec<_> = query.split_whitespace().collect();
    let starts = |word: &str, term: &&str| word.starts_with(*term);
    terms
        .iter()
        .any(|term| term.len() >= 4 && main.iter().any(|word| starts(word, term)))
        && terms.iter().all(|term| {
            main.iter()
                .copied()
                .chain(more.split_whitespace())
                .any(|word| starts(word, term))
        })
}

/// Whether the light look was asked for, or the dark one.
pub(super) fn wants_look(query: &str) -> Option<bool> {
    let more = "mode look theme apps on";
    let asked = |word| means(query, &[word], more);
    asked("light")
        .then_some(true)
        .or(asked("dark").then_some(false))
}

pub(super) fn wants_trash(query: &str) -> bool {
    means(query, &["empty", "trash"], "the bin")
}

/// Asking for the look that is there already offers the other one.
pub(super) fn look(asked: bool, now: bool) -> Extra {
    let light = if asked == now { !now } else { asked };
    let (icon, title) = if light {
        (Icon::Sun, "Use the light look")
    } else {
        (Icon::Moon, "Use the dark look")
    };
    Extra::new(icon, title, "", Do::Action(Action::Light(light)))
}

/// `timer 10` starts a timer of ten minutes.
#[cfg(target_os = "linux")]
pub(super) fn timer(minutes: u32) -> Extra {
    let unit = if minutes == 1 { "minute" } else { "minutes" };
    let title = format!("Start a timer of {minutes} {unit}");
    Extra::new(Icon::Recent, title, "", Do::Timer(minutes))
}

/// The saved sets of windows that were asked for, by name or as such.
pub(super) fn sets(query: &str, saved: &crate::window_sets::Saved) -> Vec<Extra> {
    let query = query.trim().to_lowercase();
    let terms: Vec<_> = query.split_whitespace().collect();
    if query.chars().count() < 2 {
        return Vec::new();
    }
    let sets = saved.sets.iter().filter(|set| {
        let name = set.name.to_lowercase();
        let has = |words: &str, term: &str| {
            let mut words = words.split_whitespace();
            words.any(|word| word.starts_with(term))
        };
        let about = |term: &&str| has(&name, term) || has("sets windows", term);
        terms.iter().any(about) && terms.iter().all(|term| about(term) || has("open", term))
    });
    let row = |set: &crate::window_sets::Set| {
        let open = crate::window_sets::Wish::Open(set.name.clone());
        let does = Do::Action(Action::Windows(open));
        let title = format!("Open the windows of “{}”", set.name);
        Extra::new(Icon::Grid, title, set.apps(), does)
    };
    sets.map(row).collect()
}

fn things(count: usize) -> String {
    match count {
        1 => "1 thing".to_owned(),
        count => format!("{count} things"),
    }
}

pub(super) fn trash(count: usize) -> Extra {
    if count == 0 {
        return Extra::note(Icon::Trash, "Empty Trash", "There is nothing in it");
    }
    let does = Do::Show(super::state::Shows::Trash(count));
    Extra::new(Icon::Trash, "Empty Trash", things(count), does)
}

pub(super) fn ask_trash(count: usize) -> Vec<Extra> {
    let title = format!("Delete {} for good", things(count));
    vec![
        Extra::new(
            Icon::Trash,
            title,
            "The Trash of every drive is emptied. This cannot be undone.",
            Do::EmptyTrash,
        )
        .picked(),
        Extra::new(Icon::Back, "Keep them", "", Do::Back).picked(),
    ]
}

pub(super) fn ask_end(program: &Program) -> Vec<Extra> {
    let ask = Do::End {
        program: program.clone(),
        force: false,
    };
    vec![
        Extra::new(
            Icon::Stop,
            format!("Ask {} to end", program.name),
            program.closes(),
            ask,
        )
        .picked(),
        Extra::new(Icon::Back, "Keep it running", "", Do::Back).picked(),
    ]
}

pub(super) fn still_running(program: &Program) -> Vec<Extra> {
    let force = Do::End {
        program: program.clone(),
        force: true,
    };
    let lost = format!("{} is still running. Unsaved work is lost.", program.name);
    vec![
        Extra::new(Icon::Stop, "End it now", lost, force).picked(),
        Extra::new(Icon::Back, "Leave it running", "", Do::Back).picked(),
    ]
}

fn show_in_folder(entry: &Entry) -> Option<Extra> {
    let folder = entry.path.parent().filter(|_| entry.path.is_absolute())?;
    let place = Entry {
        label: "Folder".into(),
        path: folder.to_owned(),
        kind: Kind::Folder,
    };
    Some(Extra::new(
        Icon::Folder,
        "Show in folder",
        folder.display().to_string(),
        Do::Action(Action::Launch(place)),
    ))
}

/// What can be done with an entry under Recent.
pub(super) fn recent_actions(entry: &Entry) -> Vec<Extra> {
    let open = Do::Open(entry.clone());
    let mut rows = vec![Extra::new(Icon::Forward, "Open", entry.label.clone(), open)];
    // Where its launcher lies says nothing about an app.
    if entry.kind != Kind::App {
        rows.extend(show_in_folder(entry));
    }
    let does = Do::Forget(entry.path.clone());
    rows.push(Extra::new(Icon::Close, "Remove from this list", "", does));
    rows
}

/// Keeps a result at the top, or no longer.
fn keep(action: &Action, name: &str, rules: &Rules) -> Option<Extra> {
    let key = crate::learned::key(action)?;
    Some(if rules.keeps(&key) {
        let does = Do::Rule(Change::Unkeep(key));
        Extra::new(Icon::Close, "Stop keeping at the top", "", does)
    } else {
        let name = name.to_owned();
        let does = Do::Rule(Change::Keep(Kept { key, name }));
        Extra::new(Icon::Check, "Keep at the top", "", does)
    })
}

/// The folder that a file or folder result can leave out. The top of a drive
/// is none, because nothing would be left.
fn folder_of(entry: &Entry) -> Option<&std::path::Path> {
    let folder = match entry.kind {
        Kind::App => return None,
        Kind::File => entry.path.parent()?,
        Kind::Folder => &entry.path,
    };
    folder.parent().map(|_| folder)
}

/// What can be done with a command, a settings page or one of its options.
pub(super) fn other(name: &str, action: &Action, rules: &Rules) -> Vec<Extra> {
    let open = Do::Action(action.clone());
    let mut rows = vec![Extra::new(Icon::Forward, "Open", name, open)];
    rows.extend(keep(action, name, rules));
    rows
}

/// What can be done with an app, file or folder.
pub(super) fn actions(entry: &Entry, pinned: bool, rules: &Rules) -> Vec<Extra> {
    let open = Do::Open(entry.clone());
    let mut rows = vec![Extra::new(Icon::Forward, "Open", entry.label.clone(), open)];
    #[cfg(windows)]
    if crate::catalog::can_open_as_admin(entry) {
        let does = Do::Action(Action::OpenAsAdmin(entry.clone()));
        rows.push(Extra::new(Icon::Lock, "Open as administrator", "", does));
    }
    rows.extend(show_in_folder(entry));
    let name = match entry.kind {
        Kind::App => entry.label.clone(),
        _ => entry.path.display().to_string(),
    };
    rows.extend(keep(&Action::Launch(entry.clone()), &name, rules));
    if let Some(folder) = folder_of(entry) {
        let detail = folder.display().to_string();
        let does = Do::Rule(Change::LeaveOut(folder.to_owned()));
        rows.push(Extra::new(
            Icon::Close,
            "Leave out this folder",
            detail,
            does,
        ));
    }
    let pin = if pinned {
        "Unpin from Start"
    } else {
        "Pin to Start"
    };
    let does = Do::Action(Action::Pin(entry.clone()));
    rows.push(Extra::new(Icon::Pin, pin, "", does));
    let path = entry.path.display().to_string();
    let copy = Do::Action(Action::Copy(path.clone()));
    rows.push(Extra::new(Icon::Copy, "Copy the path", path, copy));
    #[cfg(any(windows, target_os = "linux"))]
    if can_uninstall(entry) {
        let does = Do::Action(Action::Uninstall(entry.clone()));
        rows.push(Extra::new(Icon::Trash, "Uninstall", "Asks first", does));
    }
    rows
}

#[cfg(target_os = "linux")]
fn can_uninstall(entry: &Entry) -> bool {
    entry.kind == Kind::App && crate::pages::apps::can_remove(&entry.path)
}

/// Its own list says which of them can go.
#[cfg(windows)]
fn can_uninstall(entry: &Entry) -> bool {
    entry.kind == Kind::App
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_of_windows_is_found_by_its_name() {
        let set = |name: &str| crate::window_sets::Set {
            name: name.into(),
            ..Default::default()
        };
        let saved = crate::window_sets::Saved {
            sets: vec![set("Monday work"), set("Music")],
            ..Default::default()
        };
        let count = |query| sets(query, &saved).len();
        assert_eq!(count("mond"), 1);
        assert_eq!(count("open work"), 1);
        assert_eq!(count("m"), 0);
        assert_eq!(count("mu"), 1);
        assert_eq!(count("windows"), 2);
        assert_eq!(count("open"), 0);
        assert_eq!(count("work files"), 0);
    }

    #[test]
    fn the_quick_rows_need_a_clear_word() {
        assert_eq!(wants_look("Dark mode"), Some(false));
        assert_eq!(wants_look("light theme"), Some(true));
        assert_eq!(wants_look("turn dark"), None);
        for query in ["trash", "empty trash", "empty the bin", "empt"] {
            assert!(wants_trash(query), "{query}");
        }
        for query in ["tra", "bin", "the", "dar", "trash bag"] {
            assert!(
                !wants_trash(query) && wants_look(query).is_none(),
                "{query}"
            );
        }
    }

    #[test]
    fn deleting_and_ending_are_never_done_by_enter_alone() {
        let program = Program::named("xed");
        for rows in [ask_trash(3), ask_end(&program), still_running(&program)] {
            assert!(rows.iter().all(|row| row.needs_pick));
        }
        assert_eq!(ask_trash(1)[0].title, "Delete 1 thing for good");
    }

    #[test]
    fn a_recent_app_has_no_folder_to_show() {
        let titles = |kind| {
            let entry = Entry {
                label: "x".into(),
                path: std::env::temp_dir().join("x"),
                kind,
            };
            let rows = recent_actions(&entry).into_iter();
            rows.map(|row| row.title).collect::<Vec<_>>()
        };
        assert_eq!(titles(Kind::App), ["Open", "Remove from this list"]);
        assert_eq!(
            titles(Kind::File),
            ["Open", "Show in folder", "Remove from this list"]
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_an_app_that_can_go_is_offered_for_uninstalling() {
        let offered = |path: &str, kind| {
            let entry = Entry {
                label: "Notes".into(),
                path: path.into(),
                kind,
            };
            let rows = actions(&entry, false, &Rules::default());
            rows.iter().any(|row| row.title == "Uninstall")
        };
        assert!(offered("/usr/share/applications/notes.desktop", Kind::App));
        assert!(!offered(
            "/usr/share/applications/notes.desktop",
            Kind::File
        ));
        // From something that this program knows nothing about.
        assert!(!offered("/opt/notes/notes.desktop", Kind::App));
        // This launcher opens one of our own pages.
        let ours = "/usr/share/applications/timeshift-gtk.desktop";
        assert!(!offered(ours, Kind::App));
    }

    #[test]
    fn what_can_be_done_with_a_result() {
        let entry = Entry {
            label: "Notes".into(),
            path: std::env::temp_dir().join("notes.txt"),
            kind: Kind::File,
        };
        let titles: Vec<_> = actions(&entry, true, &Rules::default())
            .iter()
            .map(|r| r.title.clone())
            .collect();
        assert_eq!(
            titles,
            [
                "Open",
                "Show in folder",
                "Keep at the top",
                "Leave out this folder",
                "Unpin from Start",
                "Copy the path"
            ]
        );
    }
}
