//! Which drives must never be erased, disconnected or renamed. Everything that
//! is not certain counts as protected.
use super::types::{Block, Content, Disks, What};
use std::collections::HashSet;

/// Folders without which the computer does not run. The last three are where a
/// system that was started from a stick keeps that stick.
const SYSTEM: [&str; 7] = [
    "/boot",
    "/home",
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
    parts
        .iter()
        .any(|(block, _)| closed(block))
        .then_some(Why::Unsure)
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
    match what {
        // These take nothing away.
        What::Connect(_) | What::Unlock(..) | What::CheckHealth => {
            let same = identity(now, drive).as_ref() == Some(seen);
            same.then_some(()).ok_or(CHANGED)
        }
        // A locked part is no reason to keep a stick in the computer.
        What::Eject => match check(seen, now, drive) {
            Err(_) if identity(now, drive).as_ref() == Some(seen) => match protection(now, drive) {
                Some(Why::Unsure) if system_blocks(now).is_some() => Ok(()),
                _ => check(seen, now, drive),
            },
            result => result,
        },
        _ => check(seen, now, drive),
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
    }
}

#[cfg(test)]
#[path = "protect_tests.rs"]
mod tests;
