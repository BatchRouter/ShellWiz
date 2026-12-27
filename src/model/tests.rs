use super::*;
use super::{
    actions::reorder,
    loading::{active_window, pinned_first},
};

static NEXT_PREFS_TEMP: AtomicU64 = AtomicU64::new(0);

fn temporary_profile() -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "ShellWiz-profile-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos(),
        NEXT_PREFS_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root).unwrap();
    root
}

fn test_entry(root: &Path, label: &str) -> Entry {
    Entry {
        label: label.into(),
        path: root.join(format!("{label}.exe")),
        kind: Kind::App,
    }
}

fn remove_preferences(path: &Path) {
    fs::remove_file(path).unwrap();
    fs::remove_file(path.with_extension("lock")).unwrap();
    fs::remove_dir(path.parent().unwrap()).unwrap();
}

#[test]
fn only_taskbar_focus_preserves_the_previous_active_window() {
    let mut tasks = [Task {
        id: 12,
        pid: 3,
        app: "Browser".into(),
        title: "My page".into(),
        package: None,
        sunset_id: None,
        icon: None,
        minimized: false,
    }];
    assert_eq!(active_window(&tasks, 0, 12, 8), 12);
    assert_eq!(active_window(&tasks, 12, 8, 8), 12);
    assert_eq!(active_window(&tasks, 12, 20, 8), 0);
    assert_eq!(active_window(&tasks, 12, 0, 8), 0);
    tasks[0].minimized = true;
    assert_eq!(active_window(&tasks, 12, 8, 8), 0);
}

#[test]
fn settings_persist_across_two_writes_in_a_temporary_profile() {
    let root = temporary_profile();
    let path = root.join("desktop.json");
    let mut prefs: Preferences = serde_json::from_str(r#"{"pins":[]}"#).unwrap();
    prefs.store(&path).unwrap();
    prefs.theme = 2;
    prefs.appearance.left = true;
    prefs.appearance.search = SearchStyle::Icon;
    prefs.appearance.start_mark = StartMark::Spark;
    prefs.pins.push(StoredPin {
        label: "Example".into(),
        path: root.clone(),
        kind: "Folder".into(),
    });
    prefs.store(&path).unwrap();
    let persisted: Preferences = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    fs::remove_file(&path).unwrap();
    fs::remove_dir(&root).unwrap();
    assert_eq!(persisted.appearance, prefs.appearance);
    assert_eq!(persisted.theme, 2);
    assert_eq!(persisted.pins[0].path, root);
}

#[test]
fn taskbar_edits_survive_independent_start_changes_and_reset() {
    let root = temporary_profile();
    let apps: Vec<_> = (0..8)
        .map(|n| test_entry(&root, &format!("App{n}")))
        .collect();
    let mut prefs = Preferences {
        pins: apps.iter().map(StoredPin::from).collect(),
        ..Default::default()
    };
    assert!(prefs.taskbar_entries().is_none());
    PinEdit::Taskbar(StoredPin::from(&apps[7]), true).apply(&mut prefs, &apps);
    assert_eq!(prefs.taskbar_entries().unwrap().len(), 7);
    PinEdit::Taskbar(StoredPin::from(&apps[0]), false).apply(&mut prefs, &apps);
    assert_eq!(prefs.entries(), apps);
    PinEdit::Remove(apps[7].path.clone()).apply(&mut prefs, &apps);
    let stored: Preferences = serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
    let bar = stored.taskbar_entries().unwrap();
    assert_eq!(bar.len(), 6);
    assert_eq!(bar.last(), Some(&apps[7]));
    assert!(!bar.contains(&apps[0]));
    PinEdit::Reset.apply(&mut prefs, &apps);
    assert!(prefs.taskbar_entries().is_none());
    fs::remove_dir(&root).unwrap();
}

#[test]
fn simultaneous_taskbar_saves_merge_appearance_and_pins() {
    let root = temporary_profile();
    let path = root.join("desktop.json");
    let apps = [
        test_entry(&root, "Notepad"),
        test_entry(&root, "Paint"),
        test_entry(&root, "Clock"),
    ];
    let first = Preferences {
        pins: stored_defaults(&apps),
        ..Preferences::default()
    };
    first.store(&path).unwrap();
    let before = first.settings();
    let added = test_entry(&root, "SearchWiz");
    let left = PreferenceEdits {
        before,
        after: DesktopSettings {
            appearance: Appearance {
                left: true,
                ..before.appearance
            },
            ..before
        },
        pins: &[
            PinEdit::Remove(apps[2].path.clone()),
            PinEdit::Add(StoredPin::from(&added)),
        ],
        apps: &apps,
    };
    let right = PreferenceEdits {
        before,
        after: DesktopSettings {
            indexed: false,
            appearance: Appearance {
                search: SearchStyle::Icon,
                ..before.appearance
            },
            ..before
        },
        pins: &[PinEdit::Move {
            path: apps[1].path.clone(),
            anchor: apps[0].path.clone(),
            after: false,
        }],
        apps: &apps,
    };
    let barrier = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            barrier.wait();
            Preferences::update(&path, &left).unwrap();
        });
        barrier.wait();
        Preferences::update(&path, &right).unwrap();
    });
    let stored: Preferences =
        serde_json::from_slice(&Preferences::load(&path).unwrap().unwrap()).unwrap();
    remove_preferences(&path);
    assert!(stored.appearance.left);
    assert_eq!(stored.appearance.search, SearchStyle::Icon);
    assert_eq!(stored.indexed, Some(false));
    assert_eq!(stored.entries(), [apps[1].clone(), apps[0].clone(), added]);
}

#[test]
fn a_first_save_keeps_empty_pins_written_after_startup() {
    let root = temporary_profile();
    let path = root.join("desktop.json");
    let before = Preferences::default().settings();
    assert!(Preferences::load(&path).unwrap().is_none());

    let established = Preferences {
        indexed: Some(false),
        appearance: Appearance {
            show_date: false,
            ..Appearance::default()
        },
        ..Preferences::default()
    };
    established.store(&path).unwrap();
    let edits = PreferenceEdits {
        before,
        after: DesktopSettings { theme: 2, ..before },
        pins: &[],
        apps: &[test_entry(&root, "Notepad")],
    };
    let (saved, bytes) = Preferences::update(&path, &edits).unwrap();
    assert_eq!(Preferences::load(&path).unwrap(), Some(bytes));
    remove_preferences(&path);
    assert!(saved.pins.is_empty());
    assert!(!saved.appearance.show_date);
    assert_eq!(saved.indexed, Some(false));
    assert_eq!(saved.theme, 2);
}

#[test]
fn settings_round_trip_and_old_profiles_keep_default_layout() {
    let mut prefs: Preferences = serde_json::from_str(r#"{"pins":[],"theme":2}"#).unwrap();
    assert_eq!(prefs.appearance, Appearance::default());
    let old: Preferences =
        serde_json::from_str(r#"{"pins":[],"appearance":{"left":true}}"#).unwrap();
    assert!(old.appearance.left);
    assert_eq!(old.appearance.start_mark, StartMark::Tiles);
    prefs.appearance.left = true;
    prefs.appearance.search = SearchStyle::Hidden;
    prefs.appearance.desktop_clock = false;
    let encoded = serde_json::to_string(&prefs).unwrap();
    let other: Preferences = serde_json::from_str(&encoded).unwrap();
    assert_eq!(other.appearance, prefs.appearance);
    assert_eq!(other.theme, 2);
}
#[test]
fn backdrop_receives_all_widget_combinations_together() {
    let more = cfg!(not(windows));
    for bits in 0..if more { 512 } else { 32 } {
        for theme in 0..3 {
            let sent = Appearance {
                desktop_clock: bits & 1 != 0,
                desktop_shortcuts: bits & 2 != 0,
                storage: bits & 4 != 0,
                clock_12h: bits & 8 != 0,
                sunset_icons: bits & 16 != 0,
                desktop_files: !more || bits & 32 != 0,
                own_picture: !more || bits & 64 != 0,
                desktop_system: !more || bits & 128 != 0,
                desktop_calendar: more && bits & 256 != 0,
                ..Default::default()
            };
            let mut target = Appearance::default();
            assert_eq!(
                target.apply_wallpaper_message(sent.wallpaper_message(theme)),
                theme
            );
            assert_eq!(target, sent);
        }
    }
}
#[test]
fn am_pm_at_midnight_and_noon() {
    assert_eq!(crate::clock::twelve_hour("00:02"), "12:02 AM");
    assert_eq!(crate::clock::twelve_hour("12:09"), "12:09 PM");
    assert_eq!(crate::clock::twelve_hour("21:59"), "9:59 PM");
}
#[test]
fn pin_moves_keep_target_indices_in_both_directions() {
    let mut list = vec![1, 2, 3];
    assert!(reorder(&mut list, 0, 2));
    assert_eq!(list, vec![2, 3, 1]);
    assert!(reorder(&mut list, 2, 0));
    assert!(!reorder(&mut list, 0, 3));
    assert_eq!(list, vec![1, 2, 3]);
}
#[test]
fn default_order_is_independent_of_catalog_order() {
    let apps: Vec<_> = ["Notepad", "ZipWiz", "SearchWiz", "SpaceWiz", "Unused"]
        .into_iter()
        .map(|s| Entry {
            label: s.into(),
            path: s.into(),
            kind: Kind::App,
        })
        .collect();
    let pins = default_pins(&apps);
    assert_eq!(
        pins.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(),
        ["SearchWiz", "SpaceWiz", "ZipWiz", "Notepad"]
    );
}
#[test]
fn icons_on_the_taskbar_load_before_all_others() {
    let list = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
    let mut paths = list(&["a", "b", "c", "d"]);
    pinned_first(&mut paths, &list(&["d", "gone", "b"]));
    assert_eq!(paths, list(&["d", "b", "a", "c"]));
}

#[test]
fn a_file_that_cannot_be_read_is_kept_for_repair() {
    let root = temporary_profile();
    let path = root.join("desktop.json");
    fs::create_dir_all(&root).unwrap();
    fs::write(&path, "{\"pins\": [").unwrap();
    let before = Preferences::default().settings();
    let edits = PreferenceEdits {
        before,
        after: DesktopSettings { theme: 1, ..before },
        pins: &[],
        apps: &[],
    };
    assert_eq!(Preferences::update(&path, &edits).unwrap().0.theme, 1);
    let copy = path.with_extension("unreadable.json");
    assert_eq!(fs::read(&copy).unwrap(), b"{\"pins\": [");
    // The next save finds a good file and leaves the copy alone.
    Preferences::update(&path, &edits).unwrap();
    assert_eq!(fs::read(&copy).unwrap(), b"{\"pins\": [");
    fs::remove_file(copy).unwrap();
    remove_preferences(&path);
}

#[test]
fn folders_are_saved_with_the_pins_and_stay_where_they_were() {
    use super::folders::{Folder, FolderEdit};
    let root = temporary_profile();
    let path = root.join("desktop.json");
    let apps: Vec<_> = ["A", "B", "C"].map(|name| test_entry(&root, name)).into();
    // A list of an older version has pins and nothing else.
    let old = Preferences {
        pins: apps.iter().map(StoredPin::from).collect(),
        ..Preferences::default()
    };
    let text = String::from_utf8(old.store(&path).unwrap()).unwrap();
    assert!(!text.contains("folders"));
    let mut prefs: Preferences = serde_json::from_str(&text).unwrap();
    assert!(prefs.shown_folders().is_empty());

    let join = FolderEdit::Join {
        app: apps[2].path.clone(),
        onto: apps[0].path.clone(),
    };
    PinEdit::Folder(join).apply(&mut prefs, &apps);
    prefs.store(&path).unwrap();
    let mut read: Preferences = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    let folder = Folder {
        name: String::new(),
        apps: vec![apps[0].path.clone(), apps[2].path.clone()],
    };
    assert_eq!(read.shown_folders(), [folder]);
    assert_eq!(read.entries(), apps);
    // The first one leaves a folder of three, and the folder does not move.
    let join = FolderEdit::Join {
        app: apps[1].path.clone(),
        onto: apps[0].path.clone(),
    };
    PinEdit::Folder(join).apply(&mut read, &apps);
    PinEdit::Folder(FolderEdit::TakeOut(apps[0].path.clone())).apply(&mut read, &apps);
    let order = [apps[2].clone(), apps[0].clone(), apps[1].clone()];
    assert_eq!(read.entries(), order);
    // Unpinning one of the last two ends the folder.
    PinEdit::Remove(apps[1].path.clone()).apply(&mut read, &apps);
    assert!(read.shown_folders().is_empty());
    fs::remove_file(&path).unwrap();
    fs::remove_dir(&root).unwrap();
}
