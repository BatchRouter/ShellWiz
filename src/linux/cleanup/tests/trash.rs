//! The only part that deletes at once.
use super::*;
use std::os::unix::fs::PermissionsExt;

fn throw(home: &Home, name: &str, date: &str) {
    home.file(
        format!(".local/share/Trash/info/{name}.trashinfo"),
        &format!("[Trash Info]\nPath=/was/a%20{name}\nDeletionDate={date}\n"),
    );
}

#[test]
fn what_was_thrown_away_long_ago_is_deleted_and_nothing_a_link_points_to() {
    let home = Home::new("trash");
    let outside = home.file("Documents/kept", "k");
    home.file(".local/share/Trash/files/folder/inner/f", "1234");
    let inner = home.0.join(".local/share/Trash/files/folder/inner");
    symlink(&outside, inner.join("link")).unwrap();
    symlink(home.0.join("Documents"), inner.join("folder-link")).unwrap();
    fs::set_permissions(&inner, fs::Permissions::from_mode(0o500)).unwrap();
    home.file(".local/share/Trash/files/new", "n");
    home.file(".local/share/Trash/files/no-note", "n");
    symlink(&outside, home.0.join(".local/share/Trash/files/link")).unwrap();
    throw(&home, "folder", "2020-01-01T10:00:00");
    throw(&home, "new", "2099-01-01T10:00:00");
    throw(&home, "link", "2020-01-01T10:00:00");
    let groups = home.look(0);
    assert_eq!(found(&groups, Kind::Trash), ["/was/a folder"]);
    let seen = items(groups);
    assert_eq!(seen[0].files, 3);
    let deleting: Vec<_> = seen.iter().collect();
    let result = store::clean(
        &home.places(),
        &[],
        &deleting,
        later(0),
        Running::default,
        &AtomicBool::new(false),
        &AtomicUsize::new(0),
    )
    .unwrap();
    assert_eq!((result.deleted, result.stayed), (3, 0));
    assert!(!home.0.join(".local/share/Trash/files/folder").exists());
    assert!(
        !home
            .0
            .join(".local/share/Trash/info/folder.trashinfo")
            .exists()
    );
    assert_eq!(home.read("Documents/kept").as_deref(), Some("k"));
    assert_eq!(
        home.read(".local/share/Trash/files/new").as_deref(),
        Some("n")
    );
}

#[test]
fn thirty_days_count_from_the_day_it_was_thrown_away() {
    let home = Home::new("trash-days");
    home.file(".local/share/Trash/files/a", "a");
    throw(&home, "a", "2026-06-01T10:00:00");
    let thrown = shellwiz::native::seconds(shellwiz::LocalTime {
        year: 2026,
        month: 6,
        day: 1,
        hour: 10,
        ..Default::default()
    })
    .unwrap();
    let count = |now| items(scan(&home.places(), now, &Running::default())).len();
    assert_eq!(count(thrown + 30 * DAY), 0);
    assert_eq!(count(thrown + 30 * DAY + 1), 1);
}
