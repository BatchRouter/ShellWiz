//! Where pictures go and what they are called.

use shellwiz::LocalTime;
use std::{
    fs::{self, File},
    io::{ErrorKind, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

const FAILED: &str = "The picture was not saved.";

/// The Screenshots folder in the folder for pictures.
pub fn folder() -> PathBuf {
    let pictures = crate::catalog::places()
        .into_iter()
        .find(|place| place.label == "Pictures")
        .map(|place| place.path);
    let home = std::env::home_dir().unwrap_or_default();
    pictures
        .unwrap_or_else(|| home.join("Pictures"))
        .join("Screenshots")
}

pub fn name(time: LocalTime) -> String {
    let LocalTime {
        year,
        month,
        day,
        hour,
        minute,
        second,
        ..
    } = time;
    format!("Screenshot {year}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}.png")
}

/// Writes a new file and never over one. A taken name gets a number.
pub fn write_new(wanted: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    if let Some(folder) = wanted.parent() {
        fs::create_dir_all(folder).map_err(|_| FAILED)?;
    }
    let stem = wanted.file_stem().unwrap_or_default().to_string_lossy();
    let kind = wanted.extension().unwrap_or_default().to_string_lossy();
    for number in 1..1000 {
        let path = if number == 1 {
            wanted.to_owned()
        } else {
            wanted.with_file_name(format!("{stem} ({number}).{kind}"))
        };
        match File::options().write(true).create_new(true).open(&path) {
            Ok(mut file) => {
                if file.write_all(bytes).is_err() {
                    let _ = fs::remove_file(&path);
                    return Err(FAILED.into());
                }
                return Ok(path);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(_) => break,
        }
    }
    Err(FAILED.into())
}

/// A file that only this person can read, for one of our other processes.
pub fn runtime_file(bytes: &[u8]) -> Result<PathBuf, String> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = shellwiz::native::absolute("XDG_RUNTIME_DIR").ok_or(FAILED)?;
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = folder.join(format!("wiz-shot-{}-{number}", std::process::id()));
    File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .and_then(|mut file| file.write_all(bytes))
        .map_err(|_| FAILED)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_says_when() {
        let time = LocalTime {
            year: 2026,
            month: 3,
            day: 7,
            hour: 9,
            minute: 5,
            second: 2,
            ..LocalTime::default()
        };
        assert_eq!(name(time), "Screenshot 2026-03-07 09.05.02.png");
    }

    #[test]
    fn nothing_is_written_over() {
        let folder = std::env::temp_dir().join(format!("shots-test-{}", std::process::id()));
        let wanted = folder.join("A.png");
        assert_eq!(write_new(&wanted, b"one"), Ok(wanted.clone()));
        let second = write_new(&wanted, b"two").unwrap();
        assert_eq!(second, folder.join("A (2).png"));
        assert_eq!(fs::read(&wanted).unwrap(), b"one");
        fs::remove_dir_all(folder).unwrap();
    }
}
