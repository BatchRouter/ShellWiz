//! The Trash, after the freedesktop.org specification: the one of the person,
//! and those on other drives. Everything here runs away from the screen.
use std::{
    ffi::{CString, OsString},
    fs, io,
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::{MetadataExt, PermissionsExt},
    },
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

/// How many of the last thrown away things the menu lists.
const RECENT: usize = 8;
/// A count of the size stops here, so a huge Trash cannot hold up the desktop.
const MAX_LOOKED_AT: usize = 100_000;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Dir {
    path: PathBuf,
    /// Where paths without a `/` in front start, on another drive.
    top: Option<PathBuf>,
}

/// Something that can be put back.
#[derive(Clone, Debug)]
pub struct Thrown {
    /// Where it was.
    pub from: PathBuf,
    file: PathBuf,
    info: PathBuf,
    date: String,
}

impl Thrown {
    pub fn name(&self) -> String {
        let name = self.from.file_name().unwrap_or_default();
        name.to_string_lossy().into_owned()
    }
}

#[derive(Clone, Default, Debug)]
pub struct Summary {
    /// Things that were thrown away, not the files inside their folders.
    pub count: usize,
    pub bytes: u64,
    /// The newest first.
    pub recent: Vec<Thrown>,
}

/// The Trash folders that exist or may exist.
pub fn dirs(drives: &[PathBuf]) -> Vec<Dir> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")));
    let mut dirs: Vec<_> = data
        .map(|data| Dir {
            path: data.join("Trash"),
            top: None,
        })
        .into_iter()
        .collect();
    // SAFETY: cannot fail and touches nothing.
    let user = unsafe { libc::getuid() };
    for top in drives {
        dirs.extend(drive_dirs(top, user));
    }
    dirs
}

fn drive_dirs(top: &Path, user: u32) -> Vec<Dir> {
    // Links are not followed: a stick could point them anywhere.
    let folder = |path: &Path| fs::symlink_metadata(path).ok().filter(|file| file.is_dir());
    // The same goes for the two folders inside, or emptying could delete there.
    let plain = |path: &Path| {
        ["files", "info"]
            .iter()
            .all(|part| folder(&path.join(part)).is_some())
    };
    let mut found = Vec::new();
    let own = top.join(format!(".Trash-{user}"));
    if folder(&own).is_some_and(|file| file.uid() == user) && plain(&own) {
        found.push(own);
    }
    // The shared one counts only with the sticky bit, as the rules say.
    let shared = top.join(".Trash");
    if folder(&shared).is_some_and(|file| file.permissions().mode() & 0o1000 != 0) {
        let own = shared.join(user.to_string());
        if folder(&own).is_some_and(|file| file.uid() == user) && plain(&own) {
            found.push(own);
        }
    }
    found
        .into_iter()
        .map(|path| Dir {
            path,
            top: Some(top.to_owned()),
        })
        .collect()
}

/// Changes when something is thrown away, put back or emptied.
pub fn stamp(dirs: &[Dir]) -> Vec<Option<SystemTime>> {
    dirs.iter()
        .flat_map(|dir| ["files", "info"].map(|part| dir.path.join(part)))
        .map(|path| fs::metadata(path).ok()?.modified().ok())
        .collect()
}

pub fn summary(dirs: &[Dir]) -> Summary {
    let mut summary = Summary::default();
    let mut left = MAX_LOOKED_AT;
    for dir in dirs {
        for entry in fs::read_dir(dir.path.join("files"))
            .into_iter()
            .flatten()
            .flatten()
        {
            summary.count += 1;
            summary.bytes += size(&entry.path(), &mut left);
            summary.recent.extend(thrown(dir, &entry.file_name()));
        }
    }
    summary.recent.sort_by(|a, b| b.date.cmp(&a.date));
    summary.recent.truncate(RECENT);
    summary
}

/// What lies under a path. Links count as themselves.
fn size(path: &Path, left: &mut usize) -> u64 {
    let Ok(file) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !file.is_dir() {
        return file.len();
    }
    let mut bytes = 0;
    for entry in fs::read_dir(path).into_iter().flatten().flatten() {
        if *left == 0 {
            break;
        }
        *left -= 1;
        bytes += size(&entry.path(), left);
    }
    bytes
}

fn info_of(dir: &Dir, name: &std::ffi::OsStr) -> PathBuf {
    let mut info = name.to_owned();
    info.push(".trashinfo");
    dir.path.join("info").join(info)
}

fn thrown(dir: &Dir, name: &std::ffi::OsStr) -> Option<Thrown> {
    let info = info_of(dir, name);
    let text = fs::read_to_string(&info).ok()?;
    let value = |key: &str| text.lines().find_map(|line| line.strip_prefix(key));
    let path = PathBuf::from(OsString::from_vec(decode(value("Path=")?.trim())));
    // A path that climbs out of its drive is not followed.
    if path.components().any(|part| part == Component::ParentDir) || path.file_name().is_none() {
        return None;
    }
    // Neither is one that a drive wants to have outside itself.
    let from = match &dir.top {
        Some(top) => Some(top.join(path)).filter(|path| path.starts_with(top))?,
        None => Some(path).filter(|path| path.is_absolute())?,
    };
    Some(Thrown {
        from,
        file: dir.path.join("files").join(name),
        info,
        date: value("DeletionDate=").unwrap_or_default().trim().to_owned(),
    })
}

/// Undoes the `%20` of an info file.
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

/// Puts a thing back where it was. When something is there by now, it gets a
/// number and both stay. Returns where it is.
pub fn restore(thrown: &Thrown) -> Result<PathBuf, String> {
    let failed = |error: io::Error| match error.raw_os_error() {
        Some(libc::EXDEV) => "It could not be put back: its old place is on another drive.".into(),
        _ => format!("It could not be put back: {error}"),
    };
    if let Some(folder) = thrown.from.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    for number in 1..1000 {
        let place = numbered(&thrown.from, number);
        match rename_new(&thrown.file, &place) {
            Ok(()) => {
                // Without the file, a leftover note does no harm.
                let _ = fs::remove_file(&thrown.info);
                return Ok(place);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(failed(error)),
        }
    }
    Err("There are too many files with this name.".into())
}

/// `name.txt`, then `name (2).txt`.
fn numbered(path: &Path, number: u32) -> PathBuf {
    if number == 1 {
        return path.to_owned();
    }
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(format!(" ({number})"));
    if let Some(ending) = path.extension() {
        name.push(".");
        name.push(ending);
    }
    path.with_file_name(name)
}

/// Moves without ever replacing what is there.
fn rename_new(from: &Path, to: &Path) -> io::Result<()> {
    let text = |path: &Path| CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other);
    let (old, new) = (text(from)?, text(to)?);
    // SAFETY: both names live through the call and end in a zero.
    let done = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            old.as_ptr(),
            libc::AT_FDCWD,
            new.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if done == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if !matches!(error.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS)) {
        return Err(error);
    }
    // Some drives cannot promise it, so the place is looked at first.
    match fs::symlink_metadata(to) {
        Err(missing) if missing.kind() == io::ErrorKind::NotFound => fs::rename(from, to),
        _ => Err(io::ErrorKind::AlreadyExists.into()),
    }
}

/// Deletes everything in the Trash for good. The caller asked the person first.
pub fn empty(dirs: &[Dir]) -> Result<(), String> {
    let mut kept = 0;
    for dir in dirs {
        for entry in fs::read_dir(dir.path.join("files"))
            .into_iter()
            .flatten()
            .flatten()
        {
            match delete(&entry.path()) {
                Ok(()) => {
                    let _ = fs::remove_file(info_of(dir, &entry.file_name()));
                }
                Err(_) => kept += 1,
            }
        }
    }
    match kept {
        0 => Ok(()),
        1 => Err("One thing in the Trash could not be deleted.".into()),
        _ => Err(format!("{kept} things in the Trash could not be deleted.")),
    }
}

fn delete(path: &Path) -> io::Result<()> {
    if !fs::symlink_metadata(path)?.is_dir() {
        return fs::remove_file(path);
    }
    // A folder that may not be written to keeps its files otherwise.
    open_up(path);
    fs::remove_dir_all(path)
}

fn open_up(folder: &Path) {
    let Ok(file) = fs::symlink_metadata(folder) else {
        return;
    };
    if !file.is_dir() {
        return;
    }
    let mode = file.permissions().mode();
    if mode & 0o700 != 0o700 {
        let _ = fs::set_permissions(folder, fs::Permissions::from_mode(mode | 0o700));
    }
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        open_up(&entry.path());
    }
}

pub fn size_text(bytes: u64) -> String {
    let mut amount = bytes as f64;
    let mut unit = "bytes";
    for next in ["KB", "MB", "GB", "TB"] {
        if amount < 999.5 {
            break;
        }
        amount /= 1000.;
        unit = next;
    }
    match unit {
        "bytes" if bytes == 1 => "1 byte".into(),
        _ if amount < 9.95 && unit != "bytes" => format!("{amount:.1} {unit}"),
        _ => format!("{amount:.0} {unit}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(name: &str) -> (PathBuf, Vec<Dir>) {
        let root = std::env::temp_dir().join(format!("shellwiz-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let trash = root.join("Trash");
        fs::create_dir_all(trash.join("files")).unwrap();
        fs::create_dir_all(trash.join("info")).unwrap();
        let dirs = vec![Dir {
            path: trash,
            top: Some(root.clone()),
        }];
        (root, dirs)
    }

    fn throw(dirs: &[Dir], name: &str, path: &str, date: &str, text: &str) {
        fs::write(dirs[0].path.join("files").join(name), text).unwrap();
        let info = format!("[Trash Info]\nPath={path}\nDeletionDate={date}\n");
        fs::write(info_of(&dirs[0], name.as_ref()), info).unwrap();
    }

    #[test]
    fn things_are_counted_listed_newest_first_and_put_back() {
        let (root, dirs) = fresh("trash");
        throw(&dirs, "a", "old/a%20b.txt", "2026-01-01T10:00:00", "one");
        throw(&dirs, "b", "b", "2026-02-01T10:00:00", "three");
        throw(&dirs, "out", "../out", "2026-03-01T10:00:00", "");
        throw(&dirs, "far", "/etc/far", "2026-03-02T10:00:00", "");
        let inside = dirs[0].path.join("files/folder/deep");
        fs::create_dir_all(&inside).unwrap();
        fs::write(inside.join("f"), "1234").unwrap();
        let found = summary(&dirs);
        assert_eq!((found.count, found.bytes), (5, 12));
        let names: Vec<_> = found.recent.iter().map(Thrown::name).collect();
        assert_eq!(names, ["b", "a b.txt"]);
        // Something else is there by now: both stay.
        fs::write(root.join("b"), "new").unwrap();
        assert_eq!(restore(&found.recent[0]).unwrap(), root.join("b (2)"));
        assert_eq!(fs::read_to_string(root.join("b")).unwrap(), "new");
        assert_eq!(fs::read_to_string(root.join("b (2)")).unwrap(), "three");
        // The old folder is gone and is made again.
        assert_eq!(restore(&found.recent[1]).unwrap(), root.join("old/a b.txt"));
        assert_eq!(summary(&dirs).count, 3);
        assert!(restore(&found.recent[1]).is_err());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn emptying_deletes_what_is_in_it_and_nothing_a_link_points_to() {
        let (root, dirs) = fresh("empty");
        let outside = root.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep"), "k").unwrap();
        let files = dirs[0].path.join("files");
        std::os::unix::fs::symlink(&outside, files.join("link")).unwrap();
        fs::create_dir_all(files.join("locked")).unwrap();
        fs::write(files.join("locked/f"), "f").unwrap();
        fs::set_permissions(files.join("locked"), fs::Permissions::from_mode(0o500)).unwrap();
        throw(&dirs, "a", "a", "2026-01-01T10:00:00", "a");
        empty(&dirs).unwrap();
        assert_eq!(summary(&dirs).count, 0);
        assert!(outside.join("keep").exists());
        assert_eq!(fs::read_dir(dirs[0].path.join("info")).unwrap().count(), 0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_drive_has_a_trash_only_where_the_rules_allow_one() {
        let (root, _) = fresh("drive");
        // SAFETY: cannot fail.
        let user = unsafe { libc::getuid() };
        let shared = root.join(".Trash").join(user.to_string());
        let own = root.join(format!(".Trash-{user}"));
        for folder in [&shared, &own] {
            fs::create_dir_all(folder.join("files")).unwrap();
        }
        fs::create_dir_all(shared.join("info")).unwrap();
        // The shared one is open to all, and the other one lacks a part.
        assert!(drive_dirs(&root, user).is_empty());
        fs::set_permissions(root.join(".Trash"), fs::Permissions::from_mode(0o1777)).unwrap();
        fs::create_dir_all(own.join("info")).unwrap();
        assert_eq!(drive_dirs(&root, user).len(), 2);
        // A link could point to the files of the person.
        fs::remove_dir(own.join("files")).unwrap();
        std::os::unix::fs::symlink(&root, own.join("files")).unwrap();
        assert_eq!(drive_dirs(&root, user).len(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn sizes_are_short() {
        for (bytes, text) in [
            (0, "0 bytes"),
            (1, "1 byte"),
            (999, "999 bytes"),
            (1_200, "1.2 KB"),
            (45_000_000, "45 MB"),
            (3_400_000_000, "3.4 GB"),
        ] {
            assert_eq!(size_text(bytes), text);
        }
    }
}
