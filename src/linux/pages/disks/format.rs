//! Erases a part, or a whole drive with one new part on it.
use super::super::protect::{self, Identity};
use super::super::types::{Block, Disks, Portable, What};
use super::act::{Failure, call, close};
use super::read::{BLOCK, TABLE};
use std::collections::HashMap;
use zbus::blocking::Connection;
use zbus::zvariant::Value;

type Options = HashMap<&'static str, Value<'static>>;

/// The list of parts and the kind of the one part, as old and new computers
/// expect them.
fn layout(fs: Portable) -> (&'static str, &'static str) {
    match fs {
        Portable::Linux => ("gpt", "0fc63daf-8483-4772-8e79-3d69d8477de4"),
        Portable::Everywhere => ("dos", "0x07"),
    }
}

fn format_options(fs: Portable) -> Options {
    let mut options = Options::new();
    options.insert("update-partition-type", Value::from(true));
    // Without this only the administrator could write to it.
    if fs == Portable::Linux {
        options.insert("take-ownership", Value::from(true));
    }
    options
}

/// The blocks that have to be disconnected first.
fn affected<'a>(disks: &'a Disks, drive: &str, part: Option<&str>) -> Vec<&'a Block> {
    disks
        .parts(drive)
        .into_iter()
        .filter(|(block, depth)| *depth == 0 && part.is_none_or(|part| block.name == part))
        .map(|(block, _)| block)
        .collect()
}

pub(super) fn erase(
    bus: &Connection,
    disks: &Disks,
    seen: &Identity,
    drive: &str,
    part: Option<&str>,
    fs: Portable,
) -> Result<(), Failure> {
    let gone = || Failure::Said(protect::CHANGED.into());
    let targets = affected(disks, drive, part);
    if targets.is_empty() {
        return Err(gone());
    }
    for block in targets {
        close(bus, disks, block)?;
    }
    // Disconnecting takes a while, so it is all looked at once more.
    let now = super::read().map_err(Failure::Said)?;
    let what = What::Format(part.map(str::to_owned), fs);
    protect::guard(&what, seen, &now, drive).map_err(|error| Failure::Said(error.into()))?;
    let mut blocks = now.blocks.iter();
    let target = blocks
        .find(|block| {
            block.drive.as_deref() == Some(drive)
                && match part {
                    Some(part) => block.name == part,
                    None => block.part.is_none() && !block.layered,
                }
        })
        .ok_or_else(gone)?;
    if part.is_some() {
        let body = (fs.fs(), format_options(fs));
        call(bus, &target.object, BLOCK, "Format", &body)?;
        return Ok(());
    }
    let (table, kind) = layout(fs);
    call(
        bus,
        &target.object,
        BLOCK,
        "Format",
        &(table, Options::new()),
    )?;
    let body = (
        0_u64,
        0_u64,
        kind,
        "",
        Options::new(),
        fs.fs(),
        format_options(fs),
    );
    call(
        bus,
        &target.object,
        TABLE,
        "CreatePartitionAndFormat",
        &body,
    )?;
    Ok(())
}
