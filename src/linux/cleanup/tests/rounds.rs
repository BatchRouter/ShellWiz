//! Files that go and come back.
use super::*;

#[test]
fn there_and_back_again_with_names_that_are_no_text() {
    let home = Home::new("round");
    let odd = Path::new(".cache/fontconfig").join(OsStr::from_bytes(b"\xff\n %"));
    home.file(&odd, "one");
    home.file(".cache/fontconfig/deep/two", "three");
    let result = home.clean(&items(home.look(8)), later(8));
    assert_eq!((result.moved, result.stayed), (2, 0));
    assert!(!home.0.join(&odd).exists());
    let rows = store::rows(&home.places()).unwrap().rows;
    assert_eq!((rows.len(), rows[0].files.len(), rows[0].size()), (1, 2, 8));
    // The app removed its folder meanwhile.
    fs::remove_dir_all(home.0.join(".cache/fontconfig")).unwrap();
    let back = store::bring_back(&home.places(), &rows[0].folder, None).unwrap();
    assert_eq!((back.back, back.taken, back.failed), (2, 0, 0));
    assert_eq!(home.read(&odd).as_deref(), Some("one"));
    assert_eq!(
        home.read(".cache/fontconfig/deep/two").as_deref(),
        Some("three")
    );
    assert!(store::rows(&home.places()).unwrap().rows.is_empty());
    let left = fs::read_dir(home.0.join(".local/share/ShellWiz/cleaned")).unwrap();
    assert_eq!(left.count(), 1, "only the lock");
}

#[test]
fn a_file_that_changed_since_the_look_stays() {
    let home = Home::new("changed");
    home.file(".cache/fontconfig/written", "old");
    home.file(".cache/fontconfig/swapped", "old");
    home.file(".cache/fontconfig/linked", "old");
    home.file(".cache/fontconfig/same", "old");
    let seen = items(home.look(8));
    home.file(".cache/fontconfig/written", "newer text");
    let kept = home.file("Documents/kept", "k");
    let swapped = home.0.join(".cache/fontconfig/swapped");
    fs::remove_file(&swapped).unwrap();
    symlink(kept, swapped).unwrap();
    fs::hard_link(
        home.0.join(".cache/fontconfig/linked"),
        home.0.join("second"),
    )
    .unwrap();
    let result = home.clean(&seen, later(8));
    assert_eq!((result.moved, result.stayed), (1, 3));
    assert_eq!(
        home.read(".cache/fontconfig/written").as_deref(),
        Some("newer text")
    );
    assert_eq!(home.read("Documents/kept").as_deref(), Some("k"));
}

#[test]
fn something_new_at_the_old_place_stays() {
    let home = Home::new("taken");
    home.file(".cache/fontconfig/a", "old a");
    home.file(".cache/fontconfig/b", "old b");
    home.clean(&items(home.look(8)), later(8));
    home.file(".cache/fontconfig/a", "new a");
    let row = store::rows(&home.places()).unwrap().rows.remove(0);
    let back = store::bring_back(&home.places(), &row.folder, None).unwrap();
    assert_eq!(
        back,
        Back {
            back: 1,
            taken: 1,
            failed: 0
        }
    );
    assert_eq!(home.read(".cache/fontconfig/a").as_deref(), Some("new a"));
    assert_eq!(home.read(".cache/fontconfig/b").as_deref(), Some("old b"));
    let row = store::rows(&home.places()).unwrap().rows.remove(0);
    assert_eq!(row.files.len(), 1);
    // One file can be brought back on its own.
    fs::remove_file(home.0.join(".cache/fontconfig/a")).unwrap();
    let number = Some(row.files[0].number);
    let back = store::bring_back(&home.places(), &row.folder, number).unwrap();
    assert_eq!(back.back, 1);
    assert_eq!(home.read(".cache/fontconfig/a").as_deref(), Some("old a"));
}

#[test]
fn a_link_in_the_old_place_of_a_folder_is_not_followed_back() {
    let home = Home::new("back-link");
    let outside = Home::new("back-outside");
    home.file(".cache/fontconfig/a", "a");
    home.clean(&items(home.look(8)), later(8));
    fs::remove_dir_all(home.0.join(".cache/fontconfig")).unwrap();
    symlink(&outside.0, home.0.join(".cache/fontconfig")).unwrap();
    let row = store::rows(&home.places()).unwrap().rows.remove(0);
    let back = store::bring_back(&home.places(), &row.folder, None).unwrap();
    assert_eq!((back.back, back.failed), (0, 1));
    assert_eq!(outside.read("a"), None);
    assert_eq!(store::rows(&home.places()).unwrap().rows.len(), 1);
}

#[test]
fn it_goes_after_thirty_days_and_not_a_second_before() {
    let home = Home::new("thirty");
    home.file(".cache/fontconfig/a", "a");
    let made = later(8);
    home.clean(&items(home.look(8)), made);
    let count = || store::rows(&home.places()).unwrap().rows.len();
    assert!(store::purge_due(&home.places(), made + 30 * DAY - 1).is_empty());
    assert_eq!(count(), 1);
    assert!(store::purge_due(&home.places(), made + 30 * DAY).is_empty());
    assert_eq!(count(), 0);
}

#[test]
fn freeing_deletes_only_what_the_list_names() {
    let home = Home::new("free");
    home.file(".cache/fontconfig/a", "a");
    home.clean(&items(home.look(8)), later(8));
    let row = store::rows(&home.places()).unwrap().rows.remove(0);
    let folder = Path::new(".local/share/ShellWiz/cleaned").join(&row.folder);
    home.file(folder.join("files/stranger"), "s");
    store::free(&home.places(), &row.folder).unwrap();
    assert!(!home.0.join(folder.join("files/0")).exists());
    assert_eq!(
        home.read(folder.join("files/stranger")).as_deref(),
        Some("s")
    );
    assert!(home.0.join(folder.join("list")).exists());
}

#[test]
fn a_cut_at_any_step_loses_nothing() {
    for moved in 0..=2 {
        let home = Home::new(&format!("cut-{moved}"));
        let paths = [".cache/fontconfig/a", ".cache/fontconfig/b"];
        for path in paths {
            home.file(path, path);
        }
        let folder = Path::new(".local/share/ShellWiz/cleaned/then");
        fs::create_dir_all(home.0.join(folder).join("files")).unwrap();
        let files: Vec<_> = paths.iter().map(|path| (Path::new(*path), 1)).collect();
        fs::write(
            home.0.join(folder).join("list"),
            store::write_list(later(0), &files),
        )
        .unwrap();
        for (number, path) in paths.iter().enumerate().take(moved) {
            let to = home.0.join(folder).join("files").join(number.to_string());
            fs::rename(home.0.join(path), to).unwrap();
        }
        let rows = store::rows(&home.places()).unwrap().rows;
        assert_eq!(rows.iter().map(|row| row.files.len()).sum::<usize>(), moved);
        if moved > 0 {
            store::bring_back(&home.places(), &rows[0].folder, None).unwrap();
        }
        for path in paths {
            assert_eq!(home.read(path).as_deref(), Some(path), "{moved}");
        }
        assert!(!home.0.join(folder).exists(), "{moved}");
    }
    // Cut before the list was there: nothing had moved.
    let home = Home::new("cut-list");
    for name in ["cleaned/empty", "cleaned/half/files"] {
        fs::create_dir_all(home.0.join(".local/share/ShellWiz").join(name)).unwrap();
    }
    home.file(".local/share/ShellWiz/cleaned/half/list.tmp", "shellwiz");
    let rows = store::rows(&home.places()).unwrap();
    assert!(rows.rows.is_empty() && rows.unreadable.is_empty());
    assert!(!home.0.join(".local/share/ShellWiz/cleaned/half").exists());
}

#[test]
fn a_list_that_points_outside_or_cannot_be_read_is_left_alone() {
    for path in ["../out", "/etc/passwd", "a/../../out", ""] {
        let list = store::write_list(0, &[(Path::new(path), 1)]);
        assert_eq!(store::read_list(&list), None, "{path}");
    }
    let whole = store::write_list(7, &[(Path::new("a/b"), 1)]);
    assert!(store::read_list(&whole).is_some());
    assert_eq!(store::read_list(&whole[..whole.len() - 2]), None);
    let home = Home::new("bad-list");
    let folder = Path::new(".local/share/ShellWiz/cleaned/bad");
    home.file(folder.join("files/0"), "kept");
    fs::write(
        home.0.join(folder).join("list"),
        store::write_list(0, &[(Path::new("../out"), 1)]),
    )
    .unwrap();
    let rows = store::rows(&home.places()).unwrap();
    assert_eq!((rows.rows.len(), rows.unreadable.len()), (0, 1));
    assert!(store::bring_back(&home.places(), OsStr::new("bad"), None).is_err());
    assert!(store::free(&home.places(), OsStr::new("bad")).is_err());
    assert_eq!(store::purge_due(&home.places(), later(99)).len(), 1);
    assert_eq!(home.read(folder.join("files/0")).as_deref(), Some("kept"));
}

#[test]
fn stop_leaves_the_rest_where_it_is() {
    let home = Home::new("stop");
    home.file(".cache/fontconfig/a", "a");
    let seen = items(home.look(8));
    let moving: Vec<_> = seen.iter().collect();
    let result = store::clean(
        &home.places(),
        &moving,
        &[],
        later(8),
        Running::default,
        &AtomicBool::new(true),
        &AtomicUsize::new(0),
    )
    .unwrap();
    assert_eq!(result, Cleaned::default());
    assert_eq!(home.read(".cache/fontconfig/a").as_deref(), Some("a"));
    assert!(store::rows(&home.places()).unwrap().rows.is_empty());
}
