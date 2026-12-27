//! Things that have been in the Trash of the person for more than 30 days.
//! They are deleted for good. The Trash of another drive is outside the folder
//! of the person, so it stays.
use super::{
    DAY, Places,
    fsx::{Folder, Stat},
    scan::Item,
};
use std::{
    ffi::{OsStr, OsString},
    io,
    os::unix::ffi::OsStringExt,
    path::{Path, PathBuf},
};

const OLD: i64 = 30 * DAY;
const DEPTH: u32 = 64;

fn info_name(name: &OsStr) -> OsString {
    let mut info = name.to_owned();
    info.push(".trashinfo");
    info
}

/// `2026-01-31T12:00:00`, in local time.
fn when(text: &str) -> Option<i64> {
    let (day, time) = text.trim().split_once('T')?;
    let mut day = day.split('-').map(|part| part.parse::<u16>().ok());
    let mut time = time
        .split(':')
        .map(|part| part.get(..2)?.parse::<u16>().ok());
    let time = shellwiz::LocalTime {
        year: i32::from(day.next()??),
        month: day.next()??,
        day: day.next()??,
        weekday: 0,
        hour: time.next()??,
        minute: time.next()??,
        second: time.next()??,
    };
    let real = (1..=12).contains(&time.month) && (1..=31).contains(&time.day);
    real.then(|| shellwiz::native::seconds(time))?
}

fn decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut plain = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        plain.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    plain
}

/// Where a thing was and when it was thrown away.
fn note(info: &Folder, name: &OsStr) -> Option<(PathBuf, i64)> {
    let bytes = info.read(&info_name(name)).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    let value = |key: &str| text.lines().find_map(|line| line.strip_prefix(key));
    let was = OsString::from_vec(decode(value("Path=")?.trim()));
    Some((was.into(), when(value("DeletionDate=")?)?))
}

/// Bytes and files below a folder. None when a part of it cannot be looked at,
/// such as another drive inside it.
fn size(parent: &Folder, name: &OsStr, stat: &Stat, depth: u32) -> Option<(u64, u64)> {
    if !stat.is_folder() {
        return Some((stat.size, 1));
    }
    if depth >= DEPTH || !stat.mine() {
        return None;
    }
    let folder = parent.open(Path::new(name)).ok()?;
    let mut total = (0, 0);
    for name in folder.names().ok()? {
        let inner = folder.stat(&name).ok()?;
        let (bytes, files) = size(&folder, &name, &inner, depth + 1)?;
        total = (total.0 + bytes, total.1 + files);
    }
    Some(total)
}

pub fn old(home: &Folder, places: &Places, now: i64) -> Vec<Item> {
    let trash = places.trash();
    let (Ok(files), Ok(info)) = (
        home.open(&trash.join("files")),
        home.open(&trash.join("info")),
    ) else {
        return Vec::new();
    };
    let item = |name: OsString| {
        let (was, thrown) = note(&info, &name)?;
        let stat = files.stat(&name).ok()?;
        if now - thrown <= OLD || !(stat.is_own_file() || stat.is_folder() && stat.mine()) {
            return None;
        }
        let (size, count) = size(&files, &name, &stat, 0)?;
        Some(Item {
            path: trash.join("files").join(&name),
            shown: was,
            size,
            files: count,
            since: thrown,
            stat,
            programs: &[],
        })
    };
    files
        .names()
        .unwrap_or_default()
        .into_iter()
        .filter_map(item)
        .collect()
}

fn remove(parent: &Folder, name: &OsStr, depth: u32) -> io::Result<()> {
    let stat = parent.stat(name)?;
    if !stat.is_folder() {
        return parent.unlink(name);
    }
    if depth >= DEPTH {
        return Err(io::ErrorKind::Other.into());
    }
    // Opening fails for another drive inside, which keeps it and what is above.
    let folder = parent.open(Path::new(name))?;
    folder.open_up(stat.mode);
    let mut result = Ok(());
    for name in folder.names()? {
        result = remove(&folder, &name, depth + 1).and(result);
    }
    result?;
    parent.rmdir(name)
}

/// Deletes one thing for good, when it is still the one that was looked at.
pub fn delete(home: &Folder, places: &Places, item: &Item, now: i64) -> io::Result<()> {
    let trash = places.trash();
    let files = home.open(&trash.join("files"))?;
    let info = home.open(&trash.join("info"))?;
    let name = item.path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
    let same = note(&info, name).is_some_and(|(_, thrown)| thrown == item.since)
        && files.stat(name)? == item.stat;
    if !same || now - item.since <= OLD {
        return Err(io::Error::other("It changed since it was looked at."));
    }
    remove(&files, name, 0)?;
    // Without the thing, a leftover note does no harm.
    let _ = info.unlink(&info_name(name));
    Ok(())
}
