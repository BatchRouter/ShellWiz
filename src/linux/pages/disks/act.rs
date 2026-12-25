//! Asks the disk service to do things. Every change is checked against fresh
//! data right before it happens.
use super::super::protect;
use super::super::types::{Block, Content, Disks, What};
use super::read::{self, BLOCK, ENCRYPTED, FILES, Item, LOOP, SERVICE};
use super::{format, objects, system};
use crate::control;
use std::collections::HashMap;
use zbus::blocking::Connection;
use zbus::zvariant::{DynamicType, Value};

type Options = HashMap<&'static str, Value<'static>>;

pub(super) enum Failure {
    Service(zbus::Error),
    Said(String),
}

impl From<zbus::Error> for Failure {
    fn from(error: zbus::Error) -> Self {
        Self::Service(error)
    }
}

pub(super) fn call<B>(
    bus: &Connection,
    object: &str,
    interface: &str,
    method: &str,
    body: &B,
) -> zbus::Result<()>
where
    B: serde::Serialize + DynamicType,
{
    bus.call_method(Some(SERVICE), object, Some(interface), method, body)
        .map(drop)
}

/// The sentence for a refusal of the service, by its name and detail.
fn sentence(name: &str, detail: &str) -> &'static str {
    let detail = detail.to_ascii_lowercase();
    let says = |part: &str| detail.contains(part);
    if name.ends_with("DeviceBusy") || says("target is busy") || says("device or resource busy") {
        "It is still in use. Close what uses it and try again."
    } else if says("passphrase") || says("no key available") {
        "That password is not right."
    } else if name.ends_with("NotSupported") || says("not supported") {
        "This computer cannot do that with this drive."
    } else if says("already unmounting") || says("in progress") {
        "The drive is busy with the last request. Try again in a moment."
    } else {
        "That did not work. Check the drive and try again."
    }
}

fn explain(error: &zbus::Error) -> String {
    let (name, detail) = match error {
        zbus::Error::MethodError(name, detail, _) => {
            (name.as_str(), detail.as_deref().unwrap_or_default())
        }
        _ => ("", ""),
    };
    if name.contains("NotAuthorized") || name.ends_with("AccessDenied") {
        return control::refused(error);
    }
    sentence(name, detail).to_owned()
}

/// The sentence when something cannot be disconnected.
fn busy(programs: &[String]) -> String {
    match programs {
        [] => "It is still in use. Close what uses it and try again.".into(),
        programs => format!(
            "It is still in use by {}. Close it and try again.",
            programs.join(", ")
        ),
    }
}

fn disconnect(bus: &Connection, block: &Block) -> Result<(), Failure> {
    if !block.can_mount || block.mounts.is_empty() {
        return Ok(());
    }
    call(bus, &block.object, FILES, "Unmount", &(Options::new(),)).map_err(|error| {
        let folder = &block.mounts[0];
        let why = explain(&error);
        if why.starts_with("It is still in use") {
            Failure::Said(busy(&system::users(folder)))
        } else {
            Failure::Said(why)
        }
    })
}

/// These blocks and all that is on them, each once and the top ones first.
fn top_first<'a>(disks: &'a Disks, blocks: &[&'a Block]) -> Vec<&'a Block> {
    fn add<'a>(disks: &'a Disks, block: &'a Block, found: &mut Vec<&'a Block>) {
        if found.iter().any(|known| known.name == block.name) {
            return;
        }
        for above in disks.above(&block.name) {
            add(disks, above, found);
        }
        found.push(block);
    }
    let mut found = Vec::new();
    for block in blocks {
        add(disks, block, &mut found);
    }
    found
}

/// Disconnects what is on these blocks and locks what was opened. The service
/// refuses a second time, so nothing is asked twice.
pub(super) fn close(bus: &Connection, disks: &Disks, blocks: &[&Block]) -> Result<(), Failure> {
    for block in top_first(disks, blocks) {
        disconnect(bus, block)?;
        if block.content == Content::Open {
            call(bus, &block.object, ENCRYPTED, "Lock", &(Options::new(),))?;
        }
    }
    Ok(())
}

fn eject(bus: &Connection, disks: &Disks, drive: &str) -> Result<(), Failure> {
    let parts: Vec<_> = disks.parts(drive).into_iter().map(|one| one.0).collect();
    close(bus, disks, &parts)?;
    let options = (Options::new(),);
    if let Some(image) = disks.block(drive).filter(|block| block.image) {
        return Ok(call(bus, &image.object, LOOP, "Delete", &options)?);
    }
    let power_off = disks.drive(drive).is_some_and(|drive| drive.power_off);
    let method = if power_off { "PowerOff" } else { "Eject" };
    Ok(call(bus, drive, read::DRIVE, method, &options)?)
}

fn zero_ended(text: &str) -> Value<'static> {
    Value::from([text.as_bytes(), &[0]].concat())
}

/// Where a part is put when it is connected at start.
fn folder(label: &str, uuid: &str) -> String {
    let safe: String = label
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    let tail: String = uuid
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(8)
        .collect();
    if safe.is_empty() {
        format!("/mnt/{tail}")
    } else {
        format!("/mnt/{safe}-{tail}")
    }
}

/// `nofail`, so a computer still starts when the drive is not there.
fn start_line(label: &str, uuid: &str) -> Item {
    let details = [
        ("fsname", zero_ended(&format!("UUID={uuid}"))),
        ("dir", zero_ended(&folder(label, uuid))),
        ("type", zero_ended("auto")),
        ("opts", zero_ended("nosuid,nodev,nofail,x-gvfs-show")),
        ("freq", Value::from(0_i32)),
        ("passno", Value::from(0_i32)),
    ];
    let details = details.map(|(name, value)| (name.to_owned(), value));
    ("fstab".into(), details.into_iter().collect())
}

fn at_start(bus: &Connection, block: &Block, on: bool) -> Result<(), Failure> {
    let options = Options::new();
    if on {
        let item = start_line(&block.label, &block.uuid);
        let body = (item, options);
        return Ok(call(
            bus,
            &block.object,
            BLOCK,
            "AddConfigurationItem",
            &body,
        )?);
    }
    let objects = objects(bus)?;
    let lines = objects
        .iter()
        .find(|(path, _)| path.as_str() == block.object)
        .and_then(|(_, interfaces)| interfaces.get(BLOCK))
        .map(read::configuration)
        .unwrap_or_default();
    for item in lines.into_iter().filter(|(kind, _)| kind == "fstab") {
        let body = (item, Options::new());
        call(bus, &block.object, BLOCK, "RemoveConfigurationItem", &body)?;
    }
    Ok(())
}

fn perform(
    bus: &Connection,
    disks: &Disks,
    seen: &protect::Identity,
    drive: &str,
    what: What,
) -> Result<(), Failure> {
    let part = |name: &str| {
        disks
            .block(name)
            .ok_or_else(|| Failure::Said(protect::CHANGED.into()))
    };
    let options = Options::new();
    match what {
        What::Connect(name) => {
            call(bus, &part(&name)?.object, FILES, "Mount", &(options,))?;
        }
        What::Disconnect(name) => disconnect(bus, part(&name)?)?,
        What::Lock(name) => close(bus, disks, &[part(&name)?])?,
        What::Unlock(name, password) => {
            let body = (password.text(), options);
            call(bus, &part(&name)?.object, ENCRYPTED, "Unlock", &body)?;
        }
        What::Rename(name, label) => {
            let body = (label.as_str(), options);
            call(bus, &part(&name)?.object, FILES, "SetLabel", &body)?;
        }
        What::AtStart(name, on) => at_start(bus, part(&name)?, on)?,
        What::Eject => eject(bus, disks, drive)?,
        What::CheckHealth => {
            let health = objects(bus)?
                .iter()
                .find(|(path, _)| path.as_str() == drive)
                .map(|(_, interfaces)| interfaces.contains_key(read::NVME));
            let interface = if health == Some(true) {
                read::NVME
            } else {
                read::ATA
            };
            call(
                bus,
                drive,
                interface,
                "SmartSelftestStart",
                &("short", options),
            )?;
        }
        What::Format(part, fs) => format::erase(bus, disks, seen, drive, part.as_deref(), fs)?,
    }
    Ok(())
}

pub fn run(seen: &protect::Identity, drive: &str, what: What) -> Result<(), String> {
    let now = super::read()?;
    protect::guard(&what, seen, &now, drive)?;
    let bus = control::asking_bus().map_err(|error| explain(&error))?;
    perform(&bus, &now, seen, drive, what).map_err(|failure| match failure {
        Failure::Service(error) => explain(&error),
        Failure::Said(sentence) => sentence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refusals_become_one_plain_sentence() {
        let busy_name = "org.freedesktop.UDisks2.Error.DeviceBusy";
        assert!(sentence(busy_name, "").starts_with("It is still in use"));
        let wrong = sentence(
            "x.Error.Failed",
            "Failed to activate device: No key available",
        );
        assert_eq!(wrong, "That password is not right.");
        assert!(sentence("x.Error.Failed", "odd").starts_with("That did not work"));
        assert_eq!(
            busy(&["xed".into(), "vlc".into()]),
            "It is still in use by xed, vlc. Close it and try again."
        );
    }

    #[test]
    fn each_block_is_closed_once_and_what_is_on_top_first() {
        let block = |name: &str, on: &[&str]| Block {
            name: name.into(),
            on: on.iter().map(|name| (*name).into()).collect(),
            ..Block::default()
        };
        let disks = Disks {
            blocks: vec![
                block("sdb", &[]),
                block("sdb1", &["sdb"]),
                block("dm-0", &["sdb1"]),
            ],
            ..Disks::default()
        };
        let all: Vec<_> = disks.blocks.iter().collect();
        let names: Vec<_> = top_first(&disks, &all)
            .iter()
            .map(|block| &*block.name)
            .collect();
        assert_eq!(names, ["dm-0", "sdb1", "sdb"]);
    }

    #[test]
    fn a_folder_for_start_is_safe_and_the_computer_starts_without_the_drive() {
        assert_eq!(
            folder("My Photos/..", "1234-ABCD-99"),
            "/mnt/MyPhotos-1234ABCD"
        );
        assert_eq!(folder("", "1234-ABCD"), "/mnt/1234ABCD");
        let (kind, details) = start_line("x", "u");
        assert_eq!(kind, "fstab");
        let options = Vec::<u8>::try_from(details["opts"].try_clone().unwrap()).unwrap();
        assert!(String::from_utf8(options).unwrap().contains("nofail"));
    }
}
