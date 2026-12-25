//! Turns the answer of the disk service into the page's own drives.
use super::super::types::{Block, Content, Disks, Drive, Health, Kind};
use super::system::{self, Mount};
use std::collections::HashMap;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

pub const SERVICE: &str = "org.freedesktop.UDisks2";
pub const BLOCK: &str = "org.freedesktop.UDisks2.Block";
pub const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
pub const FILES: &str = "org.freedesktop.UDisks2.Filesystem";
pub const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
pub const PARTITION: &str = "org.freedesktop.UDisks2.Partition";
pub const TABLE: &str = "org.freedesktop.UDisks2.PartitionTable";
pub const LOOP: &str = "org.freedesktop.UDisks2.Loop";
const SWAP: &str = "org.freedesktop.UDisks2.Swapspace";
pub const ATA: &str = "org.freedesktop.UDisks2.Drive.Ata";
pub const NVME: &str = "org.freedesktop.UDisks2.NVMe.Controller";

pub type Properties = HashMap<String, OwnedValue>;
pub type Interfaces = HashMap<String, Properties>;
pub type Objects = HashMap<OwnedObjectPath, Interfaces>;

fn value<T>(values: &Properties, name: &str) -> Option<T>
where
    T: TryFrom<Value<'static>>,
{
    let value: &Value<'static> = values.get(name)?;
    T::try_from(value.try_clone().ok()?).ok()
}

fn text(values: &Properties, name: &str) -> String {
    value::<String>(values, name).unwrap_or_default()
}

fn yes(values: &Properties, name: &str) -> bool {
    value(values, name).unwrap_or(false)
}

fn number(values: &Properties, name: &str) -> u64 {
    value(values, name).unwrap_or(0)
}

/// Another object, where `/` means none.
fn other(values: &Properties, name: &str) -> Option<String> {
    let path: zbus::zvariant::OwnedObjectPath =
        values.get(name)?.try_clone().ok()?.try_into().ok()?;
    (path.as_str() != "/").then(|| path.as_str().to_owned())
}

/// Paths come as bytes that end with a zero.
fn path_from(mut bytes: Vec<u8>) -> String {
    if bytes.last() == Some(&0) {
        bytes.pop();
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn path(values: &Properties, name: &str) -> String {
    path_from(value(values, name).unwrap_or_default())
}

fn paths(values: &Properties, name: &str) -> Vec<String> {
    value::<Vec<Vec<u8>>>(values, name)
        .unwrap_or_default()
        .into_iter()
        .map(path_from)
        .collect()
}

/// One line of the system's start-up lists, about one block.
pub type Item = (String, HashMap<String, Value<'static>>);

pub fn configuration(values: &Properties) -> Vec<Item> {
    let Some(Value::Array(items)) = values.get("Configuration").map(|value| &**value) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let Value::Structure(item) = item else {
                return None;
            };
            let [Value::Str(kind), Value::Dict(details)] = item.fields() else {
                return None;
            };
            let details = details.iter().filter_map(|(name, value)| {
                let Value::Str(name) = name else { return None };
                let value = match value {
                    Value::Value(inner) => &**inner,
                    value => value,
                };
                Some((
                    name.to_string(),
                    value.try_clone().ok()?.try_into_owned().ok()?.into(),
                ))
            });
            Some((kind.to_string(), details.collect()))
        })
        .collect()
}

fn starts(items: &[Item]) -> Vec<String> {
    let bytes = |details: &HashMap<String, Value<'static>>, name| {
        let value = details.get(name)?.try_clone().ok()?;
        Vec::<u8>::try_from(value).ok().map(path_from)
    };
    items
        .iter()
        .filter(|(kind, _)| kind == "fstab")
        .filter_map(|(_, details)| {
            if bytes(details, "type").as_deref() == Some("swap") {
                return Some("swap".into());
            }
            bytes(details, "dir")
        })
        .filter(|folder| folder != "none")
        .collect()
}

fn content(interfaces: &Interfaces, block: &Properties) -> Content {
    let kind = text(block, "IdType");
    let usage = text(block, "IdUsage");
    let container = interfaces
        .get(PARTITION)
        .is_some_and(|part| yes(part, "IsContainer"));
    let member = ["bcache", "LVM2_member", "linux_raid_member", "zfs_member"];
    if member.contains(&&*kind) || usage == "raid" {
        Content::Member
    } else if usage == "crypto" {
        let open = interfaces
            .get(ENCRYPTED)
            .and_then(|values| other(values, "CleartextDevice"));
        if open.is_some() {
            Content::Open
        } else {
            Content::Locked
        }
    } else if kind == "swap" {
        Content::Swap
    } else if usage == "filesystem" {
        Content::Files
    } else if interfaces.contains_key(TABLE) || container {
        Content::Table
    } else {
        Content::Empty
    }
}

fn health(interfaces: &Interfaces) -> Option<Health> {
    let kelvin = |degrees: f64| (degrees > 0.).then(|| (degrees - 273.15).round() as i32);
    let testing = |values: &Properties| {
        let left: i32 = value(values, "SmartSelftestPercentRemaining").unwrap_or(-1);
        (text(values, "SmartSelftestStatus") == "inprogress").then(|| left.clamp(0, 100) as u8)
    };
    if let Some(values) = interfaces.get(ATA) {
        let measured = yes(values, "SmartSupported")
            && yes(values, "SmartEnabled")
            && number(values, "SmartUpdated") > 0;
        return measured.then(|| Health {
            failing: yes(values, "SmartFailing"),
            celsius: value(values, "SmartTemperature").and_then(kelvin),
            hours: Some(number(values, "SmartPowerOnSeconds") / 3600).filter(|hours| *hours > 0),
            testing: testing(values),
        });
    }
    let values = interfaces.get(NVME)?;
    (number(values, "SmartUpdated") > 0).then(|| Health {
        failing: value::<Vec<String>>(values, "SmartCriticalWarning")
            .is_some_and(|warnings| !warnings.is_empty()),
        celsius: value::<u16>(values, "SmartTemperature").and_then(|k| kelvin(k.into())),
        hours: Some(number(values, "SmartPowerOnHours")),
        testing: testing(values),
    })
}

fn drive(id: &str, interfaces: &Interfaces) -> Option<Drive> {
    let values = interfaces.get(DRIVE)?;
    let media = value::<Vec<String>>(values, "MediaCompatibility").unwrap_or_default();
    let bus = text(values, "ConnectionBus");
    let card = |name: &String| name.starts_with("flash");
    let kind = if bus == "sdio" || media.iter().any(card) || card(&text(values, "Media")) {
        Kind::Card
    } else if bus == "usb" {
        Kind::Usb
    } else {
        Kind::BuiltIn
    };
    let name = format!("{} {}", text(values, "Vendor"), text(values, "Model"));
    let name = name.trim();
    Some(Drive {
        id: id.to_owned(),
        name: if name.is_empty() { "Drive" } else { name }.to_owned(),
        serial: text(values, "Serial"),
        wwn: text(values, "WWN"),
        size: number(values, "Size"),
        kind,
        media: number(values, "TimeMediaDetected"),
        power_off: yes(values, "CanPowerOff"),
        ejectable: yes(values, "Ejectable"),
        health: health(interfaces),
    })
}

/// A block and what is needed to find it again in the kernel's lists.
struct Found {
    block: Block,
    number: (u32, u32),
    paths: Vec<String>,
    table: Option<String>,
    backing: String,
}

fn found(object: &str, interfaces: &Interfaces) -> Option<Found> {
    let values = interfaces.get(BLOCK)?;
    let device = path(values, "Device");
    let name = device.rsplit('/').next()?.to_owned();
    let backing = interfaces
        .get(LOOP)
        .map(|values| path(values, "BackingFile"))
        .unwrap_or_default();
    let mounts = interfaces
        .get(FILES)
        .map(|values| paths(values, "MountPoints"))
        .unwrap_or_default();
    let part = interfaces.get(PARTITION);
    let all = number(values, "DeviceNumber");
    let mut known = paths(values, "Symlinks");
    known.push(device);
    Some(Found {
        number: (
            (((all >> 8) & 0xfff) | ((all >> 32) & !0xfff)) as u32,
            ((all & 0xff) | ((all >> 12) & !0xff)) as u32,
        ),
        paths: known,
        table: part.and_then(|values| other(values, "Table")),
        block: Block {
            object: object.to_owned(),
            drive: other(values, "Drive"),
            size: number(values, "Size"),
            layered: ["dm-", "md", "bcache"]
                .iter()
                .any(|start| name.starts_with(start)),
            content: content(interfaces, values),
            fs: text(values, "IdType"),
            label: text(values, "IdLabel"),
            uuid: text(values, "IdUUID"),
            part: part.and_then(|values| value::<u32>(values, "Number")),
            swapping: interfaces
                .get(SWAP)
                .is_some_and(|values| yes(values, "Active")),
            can_mount: interfaces.contains_key(FILES),
            starts: starts(&configuration(values)),
            hidden: yes(values, "HintIgnore"),
            image: !backing.is_empty(),
            mounts,
            name,
            ..Block::default()
        },
        backing,
    })
}

/// The block whose mounted folder a file is in.
fn holder(found: &[Found], file: &str) -> Option<usize> {
    found
        .iter()
        .enumerate()
        .flat_map(|(index, one)| one.block.mounts.iter().map(move |folder| (index, folder)))
        .filter(|(_, folder)| std::path::Path::new(file).starts_with(folder))
        .max_by_key(|(_, folder)| folder.len())
        .map(|(index, _)| index)
}

/// Adds what the kernel knows. Returns true when part of the system is on
/// something that the service did not tell about.
fn mounted(found: &mut [Found], mounts: &[Mount], swaps: &[String]) -> bool {
    let mut lost = false;
    let by_path = |found: &[Found], wanted: &str| {
        found
            .iter()
            .position(|one| one.paths.iter().any(|path| path == wanted))
    };
    // Swap in memory is on no drive.
    let unknown_device = |path: &str| path.starts_with("/dev/") && !path.starts_with("/dev/zram");
    for mount in mounts {
        let index = found
            .iter()
            .position(|one| one.number == mount.number)
            .or_else(|| by_path(found, &mount.source));
        match index {
            Some(index) => {
                let folders = &mut found[index].block.mounts;
                if !folders.contains(&mount.folder) {
                    folders.push(mount.folder.clone());
                }
            }
            None => {
                lost |= super::super::protect::system_folder(&mount.folder)
                    && unknown_device(&mount.source);
            }
        }
    }
    for swap in swaps {
        let device = swap.starts_with("/dev/");
        let index = if device {
            by_path(found, swap)
        } else {
            holder(found, swap)
        };
        match index {
            Some(index) => found[index].block.swapping = true,
            None => lost |= !swap.starts_with("/dev/zram"),
        }
    }
    lost
}

/// `below` says what a layer sits on.
pub fn disks(
    objects: &Objects,
    mounts: &[Mount],
    swaps: &[String],
    below: impl Fn(&str) -> Vec<String>,
) -> Disks {
    let mut blocks: Vec<_> = objects
        .iter()
        .filter_map(|(object, interfaces)| found(object.as_str(), interfaces))
        // A loop device without a file is not in use.
        .filter(|one| !one.block.name.starts_with("loop") || one.block.size > 0)
        .collect();
    blocks.sort_by(|a, b| a.block.name.cmp(&b.block.name));
    let mut drives: Vec<_> = objects
        .iter()
        .filter_map(|(object, interfaces)| drive(object.as_str(), interfaces))
        .collect();
    let lost = mounted(&mut blocks, mounts, swaps);
    let names: HashMap<String, String> = blocks
        .iter()
        .map(|one| (one.block.object.clone(), one.block.name.clone()))
        .collect();
    for index in 0..blocks.len() {
        let one = &blocks[index];
        let on = if let Some(table) = &one.table {
            // A name that nothing has, so a gap is noticed.
            vec![names.get(table).cloned().unwrap_or_else(|| "?".into())]
        } else if one.block.layered {
            below(&one.block.name)
        } else if one.block.image {
            holder(&blocks, &one.backing)
                .map(|under| blocks[under].block.name.clone())
                .into_iter()
                .collect()
        } else {
            Vec::new()
        };
        blocks[index].block.on = on;
    }
    for one in &mut blocks {
        if one.block.image && one.table.is_none() {
            let file = one.backing.rsplit('/').next().unwrap_or_default();
            one.block.drive = Some(one.block.name.clone());
            drives.push(Drive {
                id: one.block.name.clone(),
                name: file.to_owned(),
                serial: one.backing.clone(),
                size: one.block.size,
                kind: Kind::Image,
                ..Drive::default()
            });
        }
    }
    let images: HashMap<String, String> = blocks
        .iter()
        .filter(|one| one.block.image)
        .map(|one| (one.block.name.clone(), one.block.name.clone()))
        .collect();
    for one in &mut blocks {
        if let Some(under) = one.block.on.first().and_then(|name| images.get(name))
            && one.table.is_some()
        {
            one.block.drive = Some(under.clone());
        }
    }
    for one in &mut blocks {
        let mounts = &one.block.mounts;
        one.block.used = mounts.first().and_then(|folder| system::space(folder));
    }
    // A card reader without a card is not a drive yet.
    drives.retain(|drive| drive.size > 0);
    drives.sort_by(|a, b| (a.kind as u8, &a.name, &a.id).cmp(&(b.kind as u8, &b.name, &b.id)));
    Disks {
        drives,
        blocks: blocks.into_iter().map(|one| one.block).collect(),
        lost,
    }
}

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;
