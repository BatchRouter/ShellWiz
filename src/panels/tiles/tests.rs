use super::*;

fn all(_: Kind) -> bool {
    true
}

/// A computer without Bluetooth.
fn no_bluetooth(kind: Kind) -> bool {
    kind != Kind::Bluetooth
}

#[test]
fn a_tile_is_removed_added_and_moved() {
    use Kind::*;
    let mut layout = Layout::default();
    assert_eq!(layout.shown(all), Kind::ALL);
    layout.remove(Quiet);
    layout.remove(Quiet);
    assert_eq!(layout.offered(all), [Quiet]);
    assert!(!layout.shown(all).contains(&Quiet));
    layout.add(Quiet);
    assert!(layout.offered(all).is_empty());
    assert_eq!(layout.shown(all).last(), Some(&Quiet));
    layout.move_to(Quiet, Wifi);
    assert_eq!(layout.shown(all)[..2], [Quiet, Wifi]);
    layout.move_by(Quiet, 1, all);
    assert_eq!(layout.shown(all)[..2], [Wifi, Quiet]);
    layout.move_by(Wifi, -3, all);
    assert_eq!(layout.shown(all)[0], Wifi);
    layout.move_by(Wifi, 99, all);
    assert_eq!(layout.shown(all).last(), Some(&Wifi));
}

#[test]
fn a_tile_this_computer_cannot_do_keeps_its_place() {
    use Kind::*;
    let mut layout = Layout::default();
    assert!(!layout.shown(no_bluetooth).contains(&Bluetooth));
    assert!(!layout.offered(no_bluetooth).contains(&Bluetooth));
    // One place to the right skips the tile that is not there.
    layout.move_by(Wifi, 1, no_bluetooth);
    assert_eq!(layout.shown(no_bluetooth)[..2], [NightLight, Wifi]);
    assert_eq!(layout.shown(all)[..3], [Bluetooth, NightLight, Wifi]);
}

#[test]
fn the_choice_is_stored_and_a_broken_file_is_kept_aside() {
    let folder = std::env::temp_dir().join(format!("quick-tiles-{}", std::process::id()));
    let path = folder.join("quick.json");
    assert_eq!(Layout::load(&path), Layout::default());
    let mut layout = Layout::default();
    layout.remove(Kind::Hotspot);
    layout.move_to(Kind::Power, Kind::Wifi);
    layout.store(&path).unwrap();
    assert_eq!(Layout::load(&path), layout);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    std::fs::write(&path, "{ not json").unwrap();
    assert_eq!(Layout::load(&path), Layout::default());
    assert_eq!(
        std::fs::read_to_string(folder.join("quick.unreadable.json")).unwrap(),
        "{ not json"
    );
    // Names from somewhere else are skipped and nothing is lost.
    std::fs::write(&path, r#"{"order":["power","teapot","power"]}"#).unwrap();
    let loaded = Layout::load(&path).shown(all);
    assert_eq!(loaded[..2], [Kind::Power, Kind::Wifi]);
    assert_eq!(loaded.len(), Kind::ALL.len());
    std::fs::remove_dir_all(&folder).unwrap();
}

fn with_bluetooth(on: bool) -> Shared {
    Shared {
        reads: HashMap::from([(Kind::Bluetooth, Read::switch(Kind::Bluetooth, on))]),
        ..Default::default()
    }
}

fn on(shared: &Shared) -> bool {
    shared.shown(Kind::Bluetooth).unwrap().on
}

#[test]
fn a_press_shows_at_once_and_goes_back_when_refused() {
    let mut shared = with_bluetooth(false);
    let since = shared.changes;
    assert!(shared.press(Kind::Bluetooth).unwrap().on);
    assert!(on(&shared));
    assert_eq!(shared.press(Kind::Bluetooth), None);
    // A read that began before the press is too old to use.
    assert!(!shared.refresh(since, HashMap::new()));
    assert!(on(&shared));
    let refused = Err("The system did not allow this.".to_owned());
    shared.done(
        Kind::Bluetooth,
        refused,
        Some(Read::switch(Kind::Bluetooth, false)),
    );
    assert!(!on(&shared));
    assert_eq!(
        shared.notice.as_deref(),
        Some("The system did not allow this.")
    );
    assert!(shared.press(Kind::Bluetooth).is_some());
    assert_eq!(shared.notice, None);
}

#[test]
fn a_tile_shows_the_system_and_not_the_last_press() {
    let mut shared = with_bluetooth(false);
    shared.press(Kind::Bluetooth);
    // The system said yes and stayed off.
    shared.done(
        Kind::Bluetooth,
        Ok(()),
        Some(Read::switch(Kind::Bluetooth, false)),
    );
    assert!(!on(&shared));
    let reads = HashMap::from([(Kind::Bluetooth, Read::switch(Kind::Bluetooth, true))]);
    assert!(shared.refresh(shared.changes, reads.clone()));
    assert!(on(&shared));
    assert!(!shared.refresh(shared.changes, reads));
    shared.done(Kind::Bluetooth, Ok(()), None);
    assert_eq!(shared.shown(Kind::Bluetooth), None);
}

#[test]
fn closing_the_panel_leaves_edit_mode_and_the_sentence() {
    let mut tiles = Tiles {
        editing: true,
        ..Default::default()
    };
    lock(&tiles.shared).notice = Some("Refused.".into());
    tiles.set_open(false);
    assert!(!tiles.editing);
    assert_eq!(lock(&tiles.shared).notice, None);
}
