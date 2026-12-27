//! Reads the hardware from the files of the kernel.
#[path = "hardware/crashes.rs"]
mod crashes;
#[path = "hardware/edid.rs"]
pub mod edid;
#[path = "hardware/parts.rs"]
mod parts;

use super::report::Report;
use std::path::{Path, PathBuf};

/// The test box puts made-up files elsewhere. Only debug builds listen.
pub fn at(path: &str) -> PathBuf {
    cfg!(debug_assertions)
        .then(|| std::env::var_os("SHELLWIZ_HW_ROOT"))
        .flatten()
        .map_or_else(|| Path::new("/").to_owned(), PathBuf::from)
        .join(path)
}

pub fn text(path: impl AsRef<Path>) -> String {
    std::fs::read(path)
        .map(|bytes| String::from_utf8_lossy(&bytes).trim().to_owned())
        .unwrap_or_default()
}

/// The names in a folder, in a fixed order.
pub fn entries(folder: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            (
                entry.file_name().to_string_lossy().into_owned(),
                entry.path(),
            )
        })
        .collect();
    found.sort();
    found
}

/// The computer's name and the names of its people.
fn names() -> Vec<String> {
    let mut names = vec![text(at("proc/sys/kernel/hostname"))];
    for line in text(at("etc/passwd")).lines() {
        let fields: Vec<_> = line.split(':').collect();
        let person = fields.get(2).and_then(|uid| uid.parse::<u32>().ok());
        if person.is_some_and(|uid| (1000..65534).contains(&uid)) {
            names.push(fields[0].to_owned());
            let real = fields.get(4).and_then(|field| field.split(',').next());
            let real = real.unwrap_or_default();
            names.push(real.to_owned());
            names.extend(real.split_whitespace().map(str::to_owned));
        }
    }
    names.extend(std::env::var("USER").ok());
    names
}

pub fn read() -> Report {
    let (items, mut private) = parts::read();
    private.extend(names());
    Report {
        items,
        crashes: crashes::read(),
        private,
    }
}
