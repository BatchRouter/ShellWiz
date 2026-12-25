use super::*;
use crate::pages::disks::types::{Drive, Portable, What};

fn block(name: &str, drive: &str, content: Content) -> Block {
    Block {
        name: name.into(),
        drive: (!drive.is_empty()).then(|| drive.into()),
        content,
        ..Block::default()
    }
}

fn part(name: &str, drive: &str, content: Content) -> Block {
    Block {
        on: vec![drive.into()],
        size: 100,
        ..block(name, drive, content)
    }
}

fn layer(name: &str, on: &[&str], content: Content) -> Block {
    Block {
        layered: true,
        on: on.iter().map(|name| (*name).into()).collect(),
        ..block(name, "", content)
    }
}

fn at(mut block: Block, folder: &str) -> Block {
    block.mounts.push(folder.into());
    block
}

fn whole(name: &str) -> Block {
    block(name, name, Content::Table)
}

/// A computer with its system on a plain drive, and the other blocks.
fn computer(others: Vec<Block>) -> Disks {
    let mut blocks = vec![whole("sys"), at(part("sys1", "sys", Content::Files), "/")];
    blocks.extend(others);
    let mut ids: Vec<String> = blocks.iter().filter_map(|b| b.drive.clone()).collect();
    ids.dedup();
    let drives = ids
        .into_iter()
        .map(|id| Drive {
            name: "Disk".into(),
            serial: format!("serial {id}"),
            id,
            ..Drive::default()
        })
        .collect();
    Disks {
        drives,
        blocks,
        lost: false,
    }
}

#[test]
fn folders_of_the_system_are_known() {
    let system = [
        "/",
        "/bin",
        "/boot",
        "/boot/efi",
        "/dev",
        "/efi",
        "/etc",
        "/home",
        "/lib",
        "/lib64",
        "/nix",
        "/opt",
        "/proc",
        "/root",
        "/sbin",
        "/snap",
        "/srv",
        "/sys",
        "/sysroot",
        "/tmp",
        "/usr",
        "/var",
        "/var/log",
    ];
    for folder in system {
        assert!(system_folder(folder), "{folder}");
    }
    let free = [
        "/media/anna/stick",
        "/mnt/data",
        "/run/media/anna/x",
        "/data",
        "/variable",
        "/homework",
        "/optical",
        "/etcetera",
    ];
    for folder in free {
        assert!(!system_folder(folder), "{folder}");
    }
}

#[test]
fn a_stick_and_a_data_drive_are_free() {
    let disks = computer(vec![
        whole("sdb"),
        at(part("sdb1", "sdb", Content::Files), "/media/anna/stick"),
    ]);
    assert_eq!(protection(&disks, "sdb"), None);
    assert_eq!(protection(&disks, "sys"), Some(Why::System));
}

/// The root and swap are volumes inside an encrypted part.
#[test]
fn a_system_on_encryption_and_volumes_protects_its_drive() {
    let mut swap = layer("dm-2", &["dm-0"], Content::Swap);
    swap.swapping = true;
    let disks = Disks {
        blocks: vec![
            whole("nvme0n1"),
            at(part("p1", "nvme0n1", Content::Files), "/boot/efi"),
            at(part("p2", "nvme0n1", Content::Files), "/boot"),
            part("p3", "nvme0n1", Content::Open),
            layer("dm-0", &["p3"], Content::Member),
            at(layer("dm-1", &["dm-0"], Content::Files), "/"),
            swap,
        ],
        drives: vec![Drive {
            id: "nvme0n1".into(),
            ..Drive::default()
        }],
        lost: false,
    };
    assert_eq!(protection(&disks, "nvme0n1"), Some(Why::System));
    // Without /boot, the root alone is enough.
    let mut only_root = disks.clone();
    only_root
        .blocks
        .retain(|block| !["p1", "p2", "dm-2"].contains(&&*block.name));
    assert_eq!(protection(&only_root, "nvme0n1"), Some(Why::System));
}

#[test]
fn swap_on_another_disk_protects_that_disk() {
    let mut swap = part("sdc1", "sdc", Content::Swap);
    swap.swapping = true;
    let disks = computer(vec![whole("sdc"), swap]);
    assert_eq!(protection(&disks, "sdc"), Some(Why::System));
    let mut later = part("sdd1", "sdd", Content::Swap);
    later.starts.push("swap".into());
    let disks = computer(vec![whole("sdd"), later]);
    assert_eq!(protection(&disks, "sdd"), Some(Why::System));
}

#[test]
fn a_folder_that_is_opened_at_start_counts() {
    let mut home = part("sdc1", "sdc", Content::Files);
    home.starts.push("/home".into());
    assert_eq!(
        protection(&computer(vec![whole("sdc"), home]), "sdc"),
        Some(Why::System)
    );
}

#[test]
fn a_stick_the_system_started_from_is_protected() {
    let mut disks = computer(vec![
        whole("sdb"),
        at(part("sdb1", "sdb", Content::Files), "/cdrom"),
    ]);
    // The root is an image file on the stick.
    disks.blocks[1] = at(layer("loop0", &["sdb1"], Content::Files), "/");
    assert_eq!(protection(&disks, "sdb"), Some(Why::System));
}

#[test]
fn a_disc_image_is_free_and_protects_nothing() {
    let mut image = block("loop1", "loop1", Content::Files);
    image.on.push("sys1".into());
    let disks = computer(vec![at(image, "/media/anna/disc")]);
    assert_eq!(protection(&disks, "loop1"), None);
}

#[test]
fn a_system_in_an_image_nobody_can_place_protects_everything() {
    let mut disks = computer(vec![whole("sdb"), block("loop0", "loop0", Content::Files)]);
    disks.blocks[3] = at(disks.blocks[3].clone(), "/var");
    disks.blocks[3].image = true;
    assert_eq!(protection(&disks, "sdb"), Some(Why::Unsure));
}

#[test]
fn a_missing_parent_of_the_system_protects_everything() {
    let stick = || vec![whole("sdb"), part("sdb1", "sdb", Content::Files)];
    let mut disks = computer(stick());
    disks.blocks[1].on = vec!["gone".into()];
    assert_eq!(protection(&disks, "sdb"), Some(Why::Unsure));
    let mut disks = computer(stick());
    disks.blocks[1] = at(layer("dm-0", &[], Content::Files), "/");
    assert_eq!(protection(&disks, "sdb"), Some(Why::Unsure));
}

#[test]
fn an_unknown_root_protects_everything() {
    let mut disks = computer(vec![whole("sdb")]);
    disks.lost = true;
    assert_eq!(protection(&disks, "sdb"), Some(Why::Unsure));
    let mut disks = computer(vec![whole("sdb")]);
    disks.blocks.remove(1);
    assert_eq!(protection(&disks, "sdb"), Some(Why::Unsure));
    assert_eq!(protection(&computer(vec![]), "nothing"), Some(Why::Unsure));
}

#[test]
fn what_is_locked_or_not_put_together_is_not_known() {
    for content in [Content::Locked, Content::Member, Content::Open] {
        let disks = computer(vec![whole("sdb"), part("sdb1", "sdb", content)]);
        assert_eq!(protection(&disks, "sdb"), Some(Why::Unsure), "{content:?}");
    }
    let disks = computer(vec![
        whole("sdb"),
        part("sdb1", "sdb", Content::Open),
        at(layer("dm-0", &["sdb1"], Content::Files), "/media/anna/x"),
    ]);
    assert_eq!(protection(&disks, "sdb"), None);
}

#[test]
fn every_drive_of_a_mirror_under_the_system_is_protected() {
    let mut disks = computer(vec![
        whole("sda"),
        whole("sdb"),
        part("sda1", "sda", Content::Member),
        part("sdb1", "sdb", Content::Member),
        layer("md0", &["sda1", "sdb1"], Content::Files),
    ]);
    disks.blocks[1].mounts.clear();
    disks.blocks.last_mut().unwrap().mounts.push("/".into());
    assert_eq!(protection(&disks, "sda"), Some(Why::System));
    assert_eq!(protection(&disks, "sdb"), Some(Why::System));
}

#[test]
fn every_drive_of_a_spread_file_system_is_protected() {
    let spread = |mut block: Block| {
        block.fs = "btrfs".into();
        block.uuid = "u".into();
        block
    };
    let mut disks = computer(vec![
        whole("sdb"),
        spread(part("sdb1", "sdb", Content::Files)),
    ]);
    disks.blocks[1] = spread(disks.blocks[1].clone());
    assert_eq!(protection(&disks, "sdb"), Some(Why::System));
}

#[test]
fn two_drives_with_the_same_name_are_told_apart() {
    let disks = computer(vec![
        whole("sdb"),
        part("sdb1", "sdb", Content::Files),
        whole("sdc"),
        part("sdc1", "sdc", Content::Files),
    ]);
    let first = identity(&disks, "sdb").unwrap();
    assert_ne!(first, identity(&disks, "sdc").unwrap());
    assert_eq!(check(&first, &disks, "sdb"), Ok(()));
    assert_eq!(check(&first, &disks, "sdc"), Err(CHANGED));
}

#[test]
fn a_drive_replaced_between_question_and_answer_is_left_alone() {
    let before = computer(vec![whole("sdb"), part("sdb1", "sdb", Content::Files)]);
    let seen = identity(&before, "sdb").unwrap();
    let changed = |change: fn(&mut Disks)| {
        let mut now = before.clone();
        change(&mut now);
        check(&seen, &now, "sdb")
    };
    assert_eq!(
        changed(|now| now.drives[1].serial = "other".into()),
        Err(CHANGED)
    );
    assert_eq!(changed(|now| now.drives[1].media = 2), Err(CHANGED));
    assert_eq!(
        changed(|now| now.blocks[3].uuid = "new".into()),
        Err(CHANGED)
    );
    assert_eq!(changed(|now| now.blocks.truncate(3)), Err(CHANGED));
    assert_eq!(changed(|now| now.drives.truncate(1)), Err(CHANGED));
    // Disconnecting it is not a change, but the system moving onto it is refused.
    assert_eq!(
        changed(|now| now.blocks[3].mounts.push("/media/x".into())),
        Ok(())
    );
    assert!(changed(|now| now.blocks[3].mounts.push("/home".into())).is_err());
}

#[test]
fn each_action_is_checked_for_what_it_can_take_away() {
    let disks = computer(vec![whole("sdb"), part("sdb1", "sdb", Content::Locked)]);
    let stick = identity(&disks, "sdb").unwrap();
    let system = identity(&disks, "sys").unwrap();
    let unlock = What::Unlock("sdb1".into(), Default::default());
    assert_eq!(guard(&unlock, &stick, &disks, "sdb"), Ok(()));
    assert_eq!(guard(&What::Eject, &stick, &disks, "sdb"), Ok(()));
    assert!(
        guard(
            &What::Rename("sdb1".into(), "x".into()),
            &stick,
            &disks,
            "sdb"
        )
        .is_err()
    );
    assert!(guard(&What::Eject, &system, &disks, "sys").is_err());
    assert!(guard(&What::Disconnect("sys1".into()), &system, &disks, "sys").is_err());
    assert_eq!(guard(&What::CheckHealth, &system, &disks, "sys"), Ok(()));
    assert_eq!(guard(&What::Eject, &system, &disks, "sdb"), Err(CHANGED));
    // Without knowing where the system is, nothing leaves the computer.
    let mut lost = disks.clone();
    lost.lost = true;
    assert!(guard(&What::Eject, &stick, &lost, "sdb").is_err());
}

/// Erasing one drive would destroy the other, and the question names only one.
fn assert_spread(disks: &Disks, part: &str, drive: &str) {
    assert_eq!(protection(disks, drive), Some(Why::Spread), "{drive}");
    let seen = identity(disks, drive).unwrap();
    let allowed = |what| guard(&what, &seen, disks, drive).is_ok();
    assert!(!allowed(What::Rename(part.into(), "x".into())));
    assert!(!allowed(What::Format(None, Portable::Linux)));
    assert!(allowed(What::Disconnect(part.into())));
    assert!(allowed(What::Eject));
}

#[test]
fn a_file_system_over_two_drives_keeps_both_from_being_erased() {
    let pooled = |mut block: Block| {
        block.fs = "btrfs".into();
        block.uuid = "pool".into();
        block
    };
    let disks = computer(vec![
        whole("sdb"),
        at(pooled(part("sdb1", "sdb", Content::Files)), "/mnt/pool"),
        whole("sdc"),
        pooled(part("sdc1", "sdc", Content::Files)),
    ]);
    assert_spread(&disks, "sdb1", "sdb");
    assert_spread(&disks, "sdc1", "sdc");
}

#[test]
fn a_volume_or_mirror_over_two_drives_keeps_both_from_being_erased() {
    let disks = computer(vec![
        whole("sdb"),
        part("sdb1", "sdb", Content::Member),
        whole("sdc"),
        part("sdc1", "sdc", Content::Member),
        at(layer("md0", &["sdb1", "sdc1"], Content::Files), "/mnt/pool"),
    ]);
    assert_spread(&disks, "sdb1", "sdb");
    assert_spread(&disks, "sdc1", "sdc");
}

/// The volumes of a group can each stay on one drive.
#[test]
fn a_drive_with_volumes_is_kept_when_another_drive_has_some_too() {
    let grouped = |mut block: Block| {
        block.fs = "LVM2_member".into();
        block
    };
    let mut blocks = vec![
        whole("sdb"),
        grouped(part("sdb1", "sdb", Content::Member)),
        at(layer("dm-5", &["sdb1"], Content::Files), "/mnt/data"),
    ];
    assert_eq!(protection(&computer(blocks.clone()), "sdb"), None);
    blocks.extend([
        whole("sdc"),
        grouped(part("sdc1", "sdc", Content::Member)),
        at(layer("dm-6", &["sdc1"], Content::Files), "/mnt/more"),
    ]);
    let disks = computer(blocks);
    assert_eq!(protection(&disks, "sdb"), Some(Why::Unsure));
    assert_eq!(protection(&disks, "sdc"), Some(Why::Unsure));
}
