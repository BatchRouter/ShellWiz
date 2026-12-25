//! What the kernel says about mounts, swap and layers. It is read from files,
//! because the disk service does not know all of it.
use std::path::{Path, PathBuf};

/// The test box puts made-up files elsewhere. Only debug builds listen.
fn root() -> Option<PathBuf> {
    cfg!(debug_assertions)
        .then(|| std::env::var_os("SHELLWIZ_DISK_ROOT"))
        .flatten()
        .map(PathBuf::from)
}

fn at(path: &str) -> PathBuf {
    root().map_or_else(|| Path::new("/").join(path), |root| root.join(path))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    /// Major and minor number of the device.
    pub number: (u32, u32),
    pub folder: String,
    pub source: String,
}

/// Spaces and the like are written as `\040`.
fn plain(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        let code = after
            .get(..3)
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 8).ok());
        match code {
            Some(code) if first == b'\\' => {
                bytes.push(code);
                rest = &after[3..];
            }
            _ => {
                bytes.push(first);
                rest = after;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The lines of `/proc/self/mountinfo`.
pub fn mounts(text: &str) -> Vec<Mount> {
    text.lines()
        .filter_map(|line| {
            let (before, after) = line.split_once(" - ")?;
            let mut before = before.split(' ').skip(2);
            let (major, minor) = before.next()?.split_once(':')?;
            let folder = plain(before.nth(1)?);
            Some(Mount {
                number: (major.parse().ok()?, minor.parse().ok()?),
                folder,
                source: plain(after.split(' ').nth(1)?),
            })
        })
        .collect()
}

/// The files and devices in `/proc/swaps`.
pub fn swaps(text: &str) -> Vec<String> {
    text.lines()
        .skip(1)
        .filter_map(|line| line.split_whitespace().next())
        .map(plain)
        .collect()
}

/// `None` when the kernel cannot be asked.
pub fn read() -> Option<(Vec<Mount>, Vec<String>)> {
    let mounted = std::fs::read_to_string(at("proc/self/mountinfo")).ok()?;
    let swapping = std::fs::read_to_string(at("proc/swaps")).ok()?;
    Some((mounts(&mounted), swaps(&swapping)))
}

/// The devices a layer such as `dm-0` sits on.
pub fn below(name: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(at("sys/class/block").join(name).join("slaves")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

/// Used and total bytes of what is mounted in a folder.
pub fn space(folder: &str) -> Option<(u64, u64)> {
    if let Some(root) = root() {
        let text = std::fs::read_to_string(root.join("space")).ok()?;
        return text.lines().find_map(|line| {
            let mut words = line.split('\t');
            (words.next()? == folder).then_some(())?;
            Some((words.next()?.parse().ok()?, words.next()?.parse().ok()?))
        });
    }
    let path = std::ffi::CString::new(folder).ok()?;
    let mut found = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: the path ends with a zero and the answer is read only on success.
    let found = unsafe {
        (libc::statvfs(path.as_ptr(), found.as_mut_ptr()) == 0).then(|| found.assume_init())?
    };
    let block = found.f_frsize as u64;
    let total = (found.f_blocks as u64).saturating_mul(block);
    let free = (found.f_bfree as u64).saturating_mul(block);
    Some((total.saturating_sub(free), total))
}

/// The programs of this person that have something open in a folder.
pub fn users(folder: &str) -> Vec<String> {
    let inside = |link: PathBuf| std::fs::read_link(link).is_ok_and(|to| to.starts_with(folder));
    let Ok(processes) = std::fs::read_dir(at("proc")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = processes
        .flatten()
        .map(|entry| entry.path())
        .filter(|process| {
            inside(process.join("cwd"))
                || std::fs::read_dir(process.join("fd"))
                    .is_ok_and(|open| open.flatten().any(|file| inside(file.path())))
        })
        .filter_map(|process| std::fs::read_to_string(process.join("comm")).ok())
        .map(|name| name.trim().to_owned())
        .collect();
    names.sort();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mounts_and_swaps_are_read() {
        let found = mounts(
            "36 1 253:1 / / rw shared:1 - ext4 /dev/mapper/vg-root rw\n\
             40 36 8:17 / /media/anna/My\\040Stick rw - vfat /dev/sdb1 rw\n\
             broken line\n",
        );
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].number, &*found[0].folder), ((253, 1), "/"));
        assert_eq!(found[1].folder, "/media/anna/My Stick");
        assert_eq!(found[1].source, "/dev/sdb1");
        assert_eq!(
            swaps("Filename\tType\n/swapfile file 1 0 -2\n"),
            ["/swapfile"]
        );
    }
}
