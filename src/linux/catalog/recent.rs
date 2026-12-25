//! The desktop's own list of recent files, and when apps were installed.
use std::ffi::OsString;
use std::io::Read;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use super::{home, setting};

const LARGEST_LIST: u64 = 8 * 1024 * 1024;

pub(super) fn read_text(path: &Path, most: u64) -> Option<String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .ok()?
        .take(most)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

/// The text of the list. Empty, and not read at all, while the person has
/// recent files turned off.
pub(super) fn list() -> String {
    let off = |desktop: &str| {
        let schema = format!("org.{desktop}.desktop.privacy");
        setting(&schema, "remember-recent-files").as_deref() == Some("false")
    };
    if ["cinnamon", "gnome"].into_iter().any(off) {
        return String::new();
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| home().map(|home| home.join(".local/share")));
    data.and_then(|data| read_text(&data.join("recently-used.xbel"), LARGEST_LIST))
        .unwrap_or_default()
}

/// Files and folders that are still there, the last used first, each with the
/// seconds since 1970 at which it was used.
pub fn recent_files(most: usize) -> Vec<(u64, PathBuf)> {
    used(&list())
        .into_iter()
        .filter(|(_, file)| file.exists())
        .take(most)
        .collect()
}

/// When each launcher came to this computer. A package keeps the time at which
/// it was built as the time of change of the content, so this is the time at
/// which the file itself changed here.
pub fn installed(launchers: &[PathBuf]) -> Vec<(u64, PathBuf)> {
    launchers
        .iter()
        .filter(|path| path.extension().is_some_and(|end| end == "desktop"))
        .filter_map(|path| {
            let changed = std::fs::metadata(path).ok()?.ctime();
            Some((u64::try_from(changed).ok()?, path.clone()))
        })
        .collect()
}

fn used(list: &str) -> Vec<(u64, PathBuf)> {
    let mut found: Vec<(u64, PathBuf)> = list
        .split("<bookmark ")
        .skip(1)
        .filter_map(|bookmark| {
            let file = local(&attribute(bookmark, "href")?)?;
            let when = ["modified", "visited", "added"]
                .iter()
                .filter_map(|name| seconds(&attribute(bookmark, name)?))
                .max()?;
            Some((when, file))
        })
        .collect();
    found.sort_by_key(|(when, _)| std::cmp::Reverse(*when));
    found
}

/// Seconds since 1970 of a time such as `2026-03-01T10:00:00Z`.
fn seconds(time: &str) -> Option<u64> {
    let part = |from: usize, to: usize| time.get(from..to)?.parse::<u64>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    let (hour, minute, second) = (part(11, 13)?, part(14, 16)?, part(17, 19)?);
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Years that begin in March have their leap day at the end.
    let year = year - u64::from(month < 3);
    let month = (month + 9) % 12;
    let of_year = (153 * month + 2) / 5 + day - 1;
    let days = year * 365 + year / 4 - year / 100 + year / 400 + of_year;
    let days = days.checked_sub(719_468)?;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second)
}

/// The value of an attribute inside the tag that `text` starts in.
pub(super) fn attribute(text: &str, name: &str) -> Option<String> {
    let tag = text.split('>').next()?;
    let start = tag.find(&format!("{name}=\""))? + name.len() + 2;
    let value = tag.get(start..)?.split('"').next()?;
    Some(
        value
            .replace("&apos;", "'")
            .replace("&quot;", "\"")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}

/// The path of a `file://` address.
pub(super) fn local(address: &str) -> Option<PathBuf> {
    let path = address.strip_prefix("file://")?;
    if !path.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let coded = (byte == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match coded {
            Some(coded) => {
                bytes.push(coded);
                rest = &tail[2..];
            }
            None => {
                bytes.push(byte);
                rest = tail;
            }
        }
    }
    Some(PathBuf::from(OsString::from_vec(bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_counted_from_1970() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(seconds("2000-03-01T00:00:00Z"), Some(951_868_800));
        assert_eq!(seconds("2026-12-25T12:30:05.5Z"), Some(1_798_201_805));
        for wrong in ["", "soon", "2026-13-01T00:00:00Z", "1969-01-01T00:00:00Z"] {
            assert_eq!(seconds(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn all_files_come_the_last_used_first() {
        let list = "<xbel><bookmark href=\"file:///a/old\" modified=\"2026-01-01T00:00:00Z\">\
            </bookmark><bookmark href=\"file:///a/new%20one\" added=\"2025-01-01T00:00:00Z\" \
            modified=\"2025-01-02T00:00:00Z\" visited=\"2026-02-01T00:00:00Z\"></bookmark>\
            <bookmark href=\"sftp://far/x\" modified=\"2027-01-01T00:00:00Z\"></bookmark>";
        let found: Vec<_> = used(list).into_iter().map(|(_, file)| file).collect();
        assert_eq!(
            found,
            [PathBuf::from("/a/new one"), PathBuf::from("/a/old")]
        );
    }
}
