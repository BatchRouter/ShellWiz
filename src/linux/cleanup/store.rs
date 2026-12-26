//! The folder for what was cleaned up: one folder for each time, with the
//! files under numbers and a list of where each one was.
//!
//! The list is written before anything moves and is never changed. What is in
//! the folder of files is what can be brought back, so a power cut at any
//! moment leaves each file either at its old place or in here.
use super::{DAY, KEPT_DAYS, Places, Running, fsx::Folder, places::folder_name, scan::Item, trash};
use std::{
    collections::HashSet,
    ffi::{OsStr, OsString},
    io,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::{Duration, Instant},
};

const LIST: &str = "list";
const FILES: &str = "files";
const HEAD: &[u8] = b"shellwiz-cleaned-1";
/// How often the running apps are asked for again during a long move.
const ASK_AGAIN: Duration = Duration::from_secs(3);

/// One file of a list: where it was, from the home folder, and its size.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub number: usize,
    pub path: PathBuf,
    pub size: u64,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub folder: OsString,
    /// Seconds since 1970.
    pub made: i64,
    /// What can still be brought back, in the order of the list.
    pub files: Vec<Entry>,
    /// Their size, added up once.
    pub bytes: u64,
}

impl Row {
    pub fn goes(&self) -> i64 {
        self.made.saturating_add(KEPT_DAYS * DAY)
    }
}

#[derive(Debug, Default)]
pub struct Rows {
    /// The newest first.
    pub rows: Vec<Row>,
    /// Folders whose list cannot be read. They are left alone.
    pub unreadable: Vec<OsString>,
}

pub fn write_list(made: i64, files: &[(&Path, u64)]) -> Vec<u8> {
    let mut list = Vec::new();
    let mut field = |bytes: &[u8]| {
        list.extend_from_slice(bytes);
        list.push(0);
    };
    field(HEAD);
    field(made.to_string().as_bytes());
    field(files.len().to_string().as_bytes());
    for (path, size) in files {
        field(path.as_os_str().as_bytes());
        field(size.to_string().as_bytes());
    }
    list
}

/// A path that stays inside the folder of the person.
fn inside(path: &Path) -> bool {
    path.file_name().is_some()
        && path
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}

/// None for anything that is not a whole list of files inside the home folder.
pub fn read_list(list: &[u8]) -> Option<(i64, Vec<Entry>)> {
    let mut fields = list.strip_suffix(&[0])?.split(|byte| *byte == 0);
    fn number<T: std::str::FromStr>(field: Option<&[u8]>) -> Option<T> {
        std::str::from_utf8(field?).ok()?.parse().ok()
    }
    if fields.next()? != HEAD {
        return None;
    }
    let made = number(fields.next())?;
    let count: usize = number(fields.next())?;
    let mut files = Vec::new();
    for at in 0..count {
        let path = PathBuf::from(OsString::from_vec(fields.next()?.to_vec()));
        if !inside(&path) {
            return None;
        }
        files.push(Entry {
            number: at,
            path,
            size: number(fields.next())?,
        });
    }
    fields.next().is_none().then_some((made, files))
}

fn stored(number: usize) -> OsString {
    number.to_string().into()
}

struct Kept {
    home: Folder,
    cleaned: Folder,
    _lock: std::fs::File,
}

/// None while nothing was ever cleaned up, unless `make`.
fn kept(places: &Places, make: bool) -> io::Result<Option<Kept>> {
    let home = Folder::root(&places.home)?;
    let cleaned = if make {
        home.make(&places.cleaned())?
    } else {
        match home.open(&places.cleaned()) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            folder => folder?,
        }
    };
    let _lock = cleaned.lock()?;
    Ok(Some(Kept {
        home,
        cleaned,
        _lock,
    }))
}

/// Removes a folder of ours that holds no file any more. One with anything
/// that is not ours in it stays.
fn drop_empty(cleaned: &Folder, name: &OsStr) {
    let Ok(folder) = cleaned.open(Path::new(name)) else {
        return;
    };
    match folder.rmdir(FILES.as_ref()) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return,
        _ => {}
    }
    let _ = folder.unlink(LIST.as_ref());
    let _ = folder.unlink(format!("{LIST}.tmp").as_ref());
    let _ = cleaned.rmdir(name);
}

/// The list of one folder and what is still there of it. `Ok(None)` for a
/// folder that never got its list, so nothing was moved into it.
fn row(cleaned: &Folder, name: &OsStr) -> io::Result<Option<Row>> {
    let folder = cleaned.open(Path::new(name))?;
    let list = match folder.read(LIST.as_ref()) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let files = folder.open(FILES.as_ref()).and_then(|files| files.names());
            return match files {
                Ok(files) if !files.is_empty() => Err(error),
                _ => Ok(None),
            };
        }
        list => list?,
    };
    let (made, mut files) = read_list(&list).ok_or(io::ErrorKind::InvalidData)?;
    let present: HashSet<_> = match folder.open(FILES.as_ref()) {
        Ok(folder) => folder.names()?.into_iter().collect(),
        Err(error) if error.kind() == io::ErrorKind::NotFound => HashSet::new(),
        Err(error) => return Err(error),
    };
    files.retain(|file| present.contains(&stored(file.number)));
    Ok(Some(Row {
        folder: name.to_owned(),
        made,
        bytes: files.iter().map(|file| file.size).sum(),
        files,
    }))
}

fn all(cleaned: &Folder) -> io::Result<Rows> {
    let mut found = Rows::default();
    for name in cleaned.names()? {
        if !cleaned.stat(&name).is_ok_and(|stat| stat.is_folder()) {
            continue;
        }
        match row(cleaned, &name) {
            Ok(Some(row)) if !row.files.is_empty() => found.rows.push(row),
            Ok(_) => drop_empty(cleaned, &name),
            Err(_) => found.unreadable.push(name),
        }
    }
    found
        .rows
        .sort_by(|a, b| (b.made, &b.folder).cmp(&(a.made, &a.folder)));
    Ok(found)
}

/// What was cleaned up. Also tidies after a power cut.
pub fn rows(places: &Places) -> Result<Rows, String> {
    let failed = |_| "What was cleaned up could not be read.".to_owned();
    match kept(places, false).map_err(failed)? {
        Some(kept) => all(&kept.cleaned).map_err(failed),
        None => Ok(Rows::default()),
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub moved: u64,
    pub deleted: u64,
    /// Changed or in use since the look, or could not be moved.
    pub stayed: u64,
}

/// A new folder for this time, with the list in it.
fn new_folder(kept: &Kept, items: &[&Item], now: i64) -> io::Result<(OsString, Folder, Folder)> {
    let mut name = folder_name(now);
    for number in 2.. {
        match kept.cleaned.mkdir(name.as_ref()) {
            Ok(()) => break,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && number < 100 => {
                name = format!("{} {number}", folder_name(now));
            }
            Err(error) => return Err(error),
        }
    }
    let folder = kept.cleaned.open(Path::new(&name))?;
    folder.mkdir(FILES.as_ref())?;
    let files: Vec<_> = items
        .iter()
        .map(|item| (item.path.as_path(), item.size))
        .collect();
    folder.write(LIST, &write_list(now, &files))?;
    kept.cleaned.sync()?;
    let files = folder.open(FILES.as_ref())?;
    Ok((name.into(), folder, files))
}

/// Whether the file is still the one that was looked at, and nothing uses it.
fn move_one(
    home: &Folder,
    item: &Item,
    files: &Folder,
    number: usize,
    running: &Running,
) -> Option<()> {
    let name = item.path.file_name()?;
    let parent = home.open(item.path.parent()?).ok()?;
    let stat = parent.stat(name).ok()?;
    if stat != item.stat
        || !stat.is_own_file()
        || running.open.contains(&(stat.dev, stat.ino))
        || running.any(item.programs)
    {
        return None;
    }
    let new = stored(number);
    parent.rename(name, files, &new).ok()?;
    // Something else could have taken the name between the look and the move.
    if files.stat(&new).ok() != Some(item.stat) {
        let _ = files.rename(&new, &parent, name);
        return None;
    }
    Some(())
}

/// Moves files aside, and deletes the things from the Trash for good. `stop`
/// ends it after the file in hand, and `done` counts the ones that had a turn.
pub fn clean(
    places: &Places,
    moving: &[&Item],
    deleting: &[&Item],
    now: i64,
    running: impl Fn() -> Running,
    stop: &AtomicBool,
    done: &AtomicUsize,
) -> Result<Cleaned, String> {
    let failed = |_| "Nothing was cleaned up, because the folder for it could not be made.";
    let kept = kept(places, true).map_err(failed)?.ok_or("")?;
    let mut result = Cleaned::default();
    let mut running_now = running();
    let mut asked = Instant::now();
    if !moving.is_empty() {
        let (name, _folder, files) = new_folder(&kept, moving, now).map_err(failed)?;
        for (number, item) in moving.iter().enumerate() {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if asked.elapsed() > ASK_AGAIN {
                running_now = running();
                asked = Instant::now();
            }
            match move_one(&kept.home, item, &files, number, &running_now) {
                Some(()) => result.moved += 1,
                None => result.stayed += 1,
            }
            done.fetch_add(1, Ordering::Relaxed);
        }
        let _ = files.sync();
        if result.moved == 0 {
            drop_empty(&kept.cleaned, &name);
        }
    }
    for item in deleting {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        match trash::delete(&kept.home, places, item, now) {
            Ok(()) => result.deleted += item.files,
            Err(_) => result.stayed += 1,
        }
        done.fetch_add(1, Ordering::Relaxed);
    }
    Ok(result)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Back {
    pub back: u64,
    /// Something new is at the old place, so the new one stays.
    pub taken: u64,
    pub failed: u64,
}

/// Puts files back where they were: all of one time, or the one with `number`.
pub fn bring_back(places: &Places, folder: &OsStr, number: Option<usize>) -> Result<Back, String> {
    let failed = |_| "The files could not be brought back.".to_owned();
    let kept = kept(places, false)
        .map_err(failed)?
        .ok_or_else(|| failed(io::ErrorKind::NotFound.into()))?;
    let found = row(&kept.cleaned, folder)
        .map_err(failed)?
        .ok_or_else(|| failed(io::ErrorKind::NotFound.into()))?;
    let files = kept
        .cleaned
        .open(&Path::new(folder).join(FILES))
        .map_err(failed)?;
    let mut result = Back::default();
    let chosen = found
        .files
        .iter()
        .filter(|file| number.is_none_or(|number| number == file.number));
    for file in chosen {
        let back = || {
            let name = file.path.file_name().ok_or(io::ErrorKind::InvalidInput)?;
            let old = file.path.parent().ok_or(io::ErrorKind::InvalidInput)?;
            // The app may have removed the folder, so it is made again.
            let parent = kept.home.make(old)?;
            files.rename(&stored(file.number), &parent, name)
        };
        match back() {
            Ok(()) => result.back += 1,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => result.taken += 1,
            Err(_) => result.failed += 1,
        }
    }
    drop_empty(&kept.cleaned, folder);
    Ok(result)
}

/// Deletes the files of one time. Only the ones that the list names.
fn delete(cleaned: &Folder, row: &Row) -> io::Result<()> {
    let files = cleaned.open(&Path::new(&row.folder).join(FILES))?;
    let mut result = Ok(());
    for file in &row.files {
        result = files.unlink(&stored(file.number)).and(result);
    }
    drop_empty(cleaned, &row.folder);
    result
}

/// Frees the space of one time now. The caller asked the person first.
pub fn free(places: &Places, folder: &OsStr) -> Result<(), String> {
    let failed = |_| "Not all of it could be deleted.".to_owned();
    let Some(kept) = kept(places, false).map_err(failed)? else {
        return Ok(());
    };
    match row(&kept.cleaned, folder).map_err(failed)? {
        Some(found) => delete(&kept.cleaned, &found).map_err(failed),
        None => Ok(()),
    }
}

/// Deletes what has been kept for 30 days. Returns what is worth a line in the log.
pub fn purge_due(places: &Places, now: i64) -> Vec<String> {
    let found = kept(places, false).and_then(|kept| {
        kept.map(|kept| all(&kept.cleaned).map(|rows| (kept, rows)))
            .transpose()
    });
    let (kept, rows) = match found {
        Ok(Some(found)) => found,
        Ok(None) => return Vec::new(),
        Err(error) => return vec![format!("Cleaned up files could not be looked at: {error}")],
    };
    let mut log: Vec<_> = rows
        .unreadable
        .iter()
        .map(|_| "A list of cleaned up files cannot be read. Its folder is left alone.".into())
        .collect();
    for row in rows.rows.iter().filter(|row| now >= row.goes()) {
        if let Err(error) = delete(&kept.cleaned, row) {
            log.push(format!(
                "Old cleaned up files could not be deleted: {error}"
            ));
        }
    }
    log
}
