use super::super::super::protect::{Why, protection};
use super::*;

fn owned(value: impl Into<Value<'static>>) -> OwnedValue {
    value.into().try_into().unwrap()
}

fn bytes(text: &str) -> Vec<u8> {
    [text.as_bytes(), &[0]].concat()
}

fn object(
    path: &str,
    interfaces: Vec<(&str, Vec<(&str, OwnedValue)>)>,
) -> (OwnedObjectPath, Interfaces) {
    let interfaces = interfaces.into_iter().map(|(name, values)| {
        let values = values
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect();
        (name.to_owned(), values)
    });
    (path.try_into().unwrap(), interfaces.collect())
}

fn link(path: &'static str) -> OwnedValue {
    owned(zbus::zvariant::ObjectPath::from_static_str_unchecked(path))
}

fn block(name: &str, number: u64, usage: &str, fs: &str) -> Vec<(&'static str, OwnedValue)> {
    vec![
        ("Device", owned(bytes(&format!("/dev/{name}")))),
        ("DeviceNumber", owned(number)),
        ("Size", owned(1000_u64)),
        ("IdUsage", owned(usage.to_owned())),
        ("IdType", owned(fs.to_owned())),
    ]
}

/// A drive with an encrypted part that holds the root, and a stick.
fn computer() -> Objects {
    let drive = |path: &str, bus: &str| {
        object(
            path,
            vec![(
                DRIVE,
                vec![
                    ("ConnectionBus", owned(bus.to_owned())),
                    ("Model", owned("Example".to_owned())),
                    ("Size", owned(1000_u64)),
                ],
            )],
        )
    };
    let mut inner = block("nvme0n1p1", 0x10301, "crypto", "crypto_LUKS");
    inner.push(("Drive", link("/d/inside")));
    let mut stick = block("sdb1", 0x811, "filesystem", "vfat");
    stick.push(("Drive", link("/d/stick")));
    [
        drive("/d/inside", ""),
        drive("/d/stick", "usb"),
        object(
            "/b/p1",
            vec![
                (BLOCK, inner),
                (ENCRYPTED, vec![("CleartextDevice", link("/b/dm"))]),
            ],
        ),
        object(
            "/b/dm",
            vec![
                (BLOCK, block("dm-0", 0xfd00, "filesystem", "ext4")),
                (FILES, vec![]),
            ],
        ),
        object("/b/sdb1", vec![(BLOCK, stick), (FILES, vec![])]),
    ]
    .into_iter()
    .collect()
}

#[test]
fn the_kernels_lists_and_layers_are_put_together() {
    let root = super::system::mounts("1 0 253:0 / / rw - ext4 /dev/mapper/root rw\n");
    let below = |name: &str| {
        assert_eq!(name, "dm-0");
        vec!["nvme0n1p1".to_owned()]
    };
    let found = disks(&computer(), &root, &[], below);
    assert_eq!(found.drives.len(), 2);
    assert_eq!(found.drives[1].kind, Kind::Usb);
    assert_eq!(found.block("dm-0").unwrap().mounts, ["/"]);
    assert_eq!(protection(&found, "/d/inside"), Some(Why::System));
    assert_eq!(protection(&found, "/d/stick"), None);
    // Without what the layer sits on, no drive is safe.
    let gap = disks(&computer(), &root, &[], |_| Vec::new());
    assert_eq!(protection(&gap, "/d/stick"), Some(Why::Unsure));
}

#[test]
fn a_part_keeps_its_number() {
    let mut values = block("sda2", 0x802, "filesystem", "ext4");
    values.push(("Drive", link("/d/stick")));
    let part = vec![("Number", owned(2_u32)), ("Table", link("/b/sda"))];
    let (path, interfaces) = object("/b/sda2", vec![(BLOCK, values), (PARTITION, part)]);
    let one = found(path.as_str(), &interfaces).unwrap();
    assert_eq!(one.block.part, Some(2));
}

#[test]
fn swap_that_cannot_be_placed_makes_every_drive_unsure() {
    let mut blocks = Vec::new();
    assert!(mounted(&mut blocks, &[], &["/dev/sdz9".into()]));
    assert!(mounted(&mut blocks, &[], &["/swapfile".into()]));
    assert!(!mounted(&mut blocks, &[], &["/dev/zram0".into()]));
}

#[test]
fn a_swap_file_counts_for_the_drive_it_is_on() {
    let root = super::system::mounts("1 0 8:17 / /mnt/data rw - vfat /dev/sdb1 rw\n");
    let found = disks(&computer(), &root, &["/mnt/data/swap".into()], |_| {
        Vec::new()
    });
    assert!(found.block("sdb1").unwrap().swapping);
}

#[test]
fn start_up_lines_are_read() {
    let line = |dir: &str, kind: &str| -> Item {
        let details = [("dir", dir), ("type", kind)]
            .map(|(name, text)| (name.to_owned(), Value::from(bytes(text))));
        ("fstab".into(), details.into_iter().collect())
    };
    let items = [line("/home", "ext4"), line("none", "swap")];
    assert_eq!(starts(&items), ["/home", "swap"]);
    let mut values = Properties::new();
    let sent = vec![(
        "fstab".to_owned(),
        items[0]
            .1
            .iter()
            .map(|(name, value)| (name.clone(), value.try_clone().unwrap()))
            .collect::<HashMap<_, _>>(),
    )];
    values.insert("Configuration".into(), owned(Value::from(sent)));
    assert_eq!(starts(&configuration(&values)), ["/home"]);
}
