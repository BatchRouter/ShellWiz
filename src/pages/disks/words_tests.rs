use super::*;

#[test]
fn sizes_are_short() {
    assert_eq!(size(0), "0 B");
    assert_eq!(size(999), "999 B");
    assert_eq!(size(7_500_000_000), "7.5 GB");
    assert_eq!(size(16_000_000_000), "16 GB");
    assert_eq!(size(999_990), "1 MB");
}

#[test]
fn a_part_says_what_it_is_and_where_it_is_open() {
    let mut block = Block {
        fs: "ext4".into(),
        size: 64_000_000_000,
        content: Content::Files,
        part: Some(2),
        used: Some((32_000_000_000, 63_000_000_000)),
        mounts: vec!["/media/anna/data".into()],
        ..Block::default()
    };
    assert_eq!(part_name(&block), "Part 2");
    assert_eq!(
        part_line(&block),
        "ext4 · 64 GB · 32 GB of 63 GB used · open in /media/anna/data"
    );
    block.content = Content::Locked;
    block.used = None;
    block.mounts.clear();
    assert_eq!(part_line(&block), "encrypted, locked · 64 GB");
    assert_eq!(filled((1, 4)), 0.25);
    assert_eq!(filled((1, 0)), 0.);
}

#[test]
fn health_is_said_plainly() {
    let health = Health {
        failing: false,
        celsius: Some(34),
        hours: Some(1200),
        testing: None,
    };
    assert_eq!(
        health_line(&health),
        "Health: fine · 34 °C · used for 1200 hours"
    );
    let failing = Health {
        failing: true,
        ..Health::default()
    };
    assert!(health_line(&failing).starts_with("Health: failing"));
}

#[test]
fn a_protected_drive_offers_nothing_that_takes_it_away() {
    let block = Block {
        can_mount: true,
        content: Content::Files,
        uuid: "u".into(),
        mounts: vec!["/".into()],
        ..Block::default()
    };
    let protected = can(&block, Kind::BuiltIn, Some(Why::System));
    assert!(protected.open && !protected.disconnect && !protected.rename && !protected.at_start);
    let free = can(&block, Kind::Usb, None);
    assert!(free.disconnect && free.rename && free.at_start && !free.connect);
    assert!(!can(&block, Kind::Image, None).at_start);
    let disc = Block {
        fs: "iso9660".into(),
        ..block.clone()
    };
    assert!(!can(&disc, Kind::Image, None).rename);
    let spread = can(&block, Kind::Usb, Some(Why::Spread));
    assert!(spread.disconnect && !spread.rename && !spread.erase);
    let drive = Drive {
        kind: Kind::Usb,
        power_off: true,
        ..Drive::default()
    };
    assert!(can_eject(&drive, None) && can_eject(&drive, Some(Why::Unsure)));
    assert!(!can_eject(&drive, Some(Why::System)));
    let inside = Drive {
        kind: Kind::BuiltIn,
        ..drive
    };
    assert!(!can_eject(&inside, None));
    assert!(can_erase_drive(
        &Drive {
            kind: Kind::Usb,
            ..inside.clone()
        },
        None
    ));
    assert!(!can_erase_drive(&inside, None));
    let part = Block {
        part: Some(1),
        ..block
    };
    assert!(can(&part, Kind::BuiltIn, None).erase);
    assert!(!can(&part, Kind::BuiltIn, Some(Why::Unsure)).erase);
    assert!(!can(&part, Kind::Image, None).erase);
}

#[test]
fn names_fit_their_file_system() {
    assert!(check_name("vfat", "HOLIDAY2026").is_ok());
    assert!(check_name("vfat", "HOLIDAY 2026").is_err());
    assert!(check_name("ext4", "abcdefgh").is_ok());
    assert!(check_name("ext4", "åäöåäöåäö").is_err());
    assert!(check_name("ntfs", "a/b").is_err());
}
