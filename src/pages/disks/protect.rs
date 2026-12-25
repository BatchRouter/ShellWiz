//! Which drives must never be erased, disconnected or renamed. Everything that
//! is not certain counts as protected.
use super::types::{Block, Content, Disks, What};
use std::collections::HashSet;

/// Folders without which the computer does not run. The last ones are where a
/// system that was started from a stick keeps that stick.
const SYSTEM: [&str; 23] = [
    "/bin",
    "/boot",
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
    "/cdrom",
    "/run/live",
    "/run/initramfs",
];

pub fn system_folder(folder: &str) -> bool {
    let under = |system: &&str| {
        folder
            .strip_prefix(system)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    folder == "/" || folder == "/isodevice" || SYSTEM.iter().any(under)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// It holds the running system or its swap.
    System,
    /// What it holds cannot be told.
    Unsure,
    /// Erasing it would also destroy what is on another drive.
    Spread,
}

/// `None` only when it is certain that the drive holds nothing of the system.
pub fn protection(disks: &Disks, drive: &str) -> Option<Why> {
    let Some(system) = system_blocks(disks) else {
        return Some(Why::Unsure);
    };
    let parts = disks.parts(drive);
    if parts.is_empty() {
        return Some(Why::Unsure);
    }
    if parts.iter().any(|(block, _)| system.contains(&*block.name)) {
        return Some(Why::System);
    }
    // A locked part, or a piece of a volume that is not put together.
    let closed = |block: &Block| {
        matches!(
            block.content,
            Content::Locked | Content::Open | Content::Member
        ) && disks.above(&block.name).next().is_none()
    };
    // Volumes of one group can each stay on one drive and still need the others.
    // Which group a part belongs to is not known here.
    let grouped = |block: &Block| block.fs == "LVM2_member";
    let here = |name: &str| parts.iter().any(|(block, _)| block.name == name);
    let elsewhere = || {
        disks
            .blocks
            .iter()
            .any(|block| grouped(block) && !here(&block.name))
    };
    if parts
        .iter()
        .any(|(block, _)| closed(block) || grouped(block) && elsewhere())
    {
        return Some(Why::Unsure);
    }
    spread(disks, &parts).then_some(Why::Spread)
}

/// Whether something on these parts also lives on another drive.
fn spread(disks: &Disks, parts: &[(&Block, usize)]) -> bool {
    let here = |name: &str| parts.iter().any(|(block, _)| block.name == name);
    parts.iter().any(|(block, _)| {
        // A volume or mirror with a piece somewhere else.
        let reaches_out = block.layered && block.on.iter().any(|below| !here(below));
        // One file system with more than one device has one identity.
        let shared = ["btrfs", "bcachefs"].contains(&&*block.fs)
            && !block.uuid.is_empty()
            && disks.blocks.iter().any(|other| {
                other.fs == block.fs && other.uuid == block.uuid && !here(&other.name)
            });
        reaches_out || shared
    })
}

/// The names of all blocks that the system needs, down to the drives. `None`
/// when the chain has a gap, because then any drive could be part of it.
fn system_blocks(disks: &Disks) -> Option<HashSet<&str>> {
    let needed = |block: &Block| {
        block.swapping
            || block
                .mounts
                .iter()
                .chain(&block.starts)
                .any(|folder| folder == "swap" || system_folder(folder))
    };
    let root = |block: &Block| block.mounts.iter().any(|folder| folder == "/");
    if disks.lost || !disks.blocks.iter().any(root) {
        return None;
    }
    let mut waiting: Vec<&Block> = disks.blocks.iter().filter(|block| needed(block)).collect();
    // One file system can be spread over several drives and be mounted as one.
    let spread: Vec<&str> = waiting
        .iter()
        .filter(|block| block.fs == "btrfs" && !block.uuid.is_empty())
        .map(|block| block.uuid.as_str())
        .collect();
    let twins = |block: &&Block| block.fs == "btrfs" && spread.contains(&&*block.uuid);
    waiting.extend(disks.blocks.iter().filter(twins));
    let mut found = HashSet::new();
    while let Some(block) = waiting.pop() {
        if !found.insert(block.name.as_str()) {
            continue;
        }
        if (block.layered || block.image) && block.on.is_empty() {
            return None;
        }
        for below in &block.on {
            waiting.push(disks.block(below)?);
        }
    }
    Some(found)
}

/// What was on a drive when the person was asked. Where things are open is not
/// part of it, because disconnecting changes that.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    name: String,
    serial: String,
    wwn: String,
    size: u64,
    media: u64,
    parts: Vec<(String, u64, String, String, String)>,
}

pub fn identity(disks: &Disks, drive: &str) -> Option<Identity> {
    let drive = disks.drive(drive)?;
    let mut parts: Vec<_> = disks
        .blocks
        .iter()
        .filter(|block| block.drive.as_deref() == Some(&drive.id) && !block.layered)
        .map(|block| {
            let text = (&block.uuid, &block.fs, &block.label);
            (
                block.name.clone(),
                block.size,
                text.0.clone(),
                text.1.clone(),
                text.2.clone(),
            )
        })
        .collect();
    parts.sort();
    Some(Identity {
        name: drive.name.clone(),
        serial: drive.serial.clone(),
        wwn: drive.wwn.clone(),
        size: drive.size,
        media: drive.media,
        parts,
    })
}

pub const CHANGED: &str = "The drives have changed, so nothing was done. Look again.";

/// Run right before any action, on fresh data.
pub fn guard(what: &What, seen: &Identity, now: &Disks, drive: &str) -> Result<(), &'static str> {
    if identity(now, drive).as_ref() != Some(seen) {
        return Err(CHANGED);
    }
    let allowed = match what {
        // These take nothing away.
        What::Connect(_) | What::Unlock(..) | What::CheckHealth => true,
        // What is spread may still be disconnected.
        What::Disconnect(_) | What::Lock(_) | What::AtStart(..) => {
            protection(now, drive) == Some(Why::Spread)
        }
        // A locked part is no reason to keep a stick in the computer.
        What::Eject => match protection(now, drive) {
            Some(Why::Spread) => true,
            Some(Why::Unsure) => system_blocks(now).is_some(),
            _ => false,
        },
        What::Rename(..) | What::Format(..) => false,
    };
    if allowed {
        Ok(())
    } else {
        check(seen, now, drive)
    }
}

/// Run right before an action that can lose something, on fresh data.
pub fn check(seen: &Identity, now: &Disks, drive: &str) -> Result<(), &'static str> {
    if identity(now, drive).as_ref() != Some(seen) {
        return Err(CHANGED);
    }
    match protection(now, drive) {
        None => Ok(()),
        Some(Why::System) => Err("This drive holds the system, so nothing was done."),
        Some(Why::Unsure) => Err("What is on this drive cannot be told, so nothing was done."),
        Some(Why::Spread) => Err("Its files are spread over several drives, so nothing was done."),
    }
}

#[cfg(test)]
#[path = "protect_tests.rs"]
mod tests;
