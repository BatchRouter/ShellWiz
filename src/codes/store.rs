//! The codes on disk. Only the person can read the file.

use super::rules;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};

/// The largest file that is read.
const MOST_BYTES: u64 = 4 << 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Code {
    pub code: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub on: bool,
    pub codes: Vec<Code>,
    /// The apps where codes are off.
    pub off: Vec<String>,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            on: true,
            codes: Vec::new(),
            off: rules::OFF_AT_FIRST
                .iter()
                .map(|app| (*app).to_owned())
                .collect(),
        }
    }
}

impl Saved {
    /// Whether anything has to listen.
    pub fn active(&self) -> bool {
        self.on && !self.codes.is_empty()
    }
}

/// Without a file, nothing was saved yet.
pub fn load(path: &Path) -> io::Result<Saved> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Saved::default()),
        Err(error) => return Err(error),
    };
    let mut data = Vec::new();
    file.take(MOST_BYTES).read_to_end(&mut data)?;
    serde_json::from_slice(&data).map_err(io::Error::other)
}

pub fn save(path: &Path, saved: &Saved) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let beside = path.with_extension("new");
    // One that was left over could have other rights.
    let _ = fs::remove_file(&beside);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&beside)?;
    file.write_all(&serde_json::to_vec_pretty(saved)?)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&beside, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_come_back_and_only_the_person_reads_them() {
        let folder = std::env::temp_dir().join(format!("wiz-codes-{}", std::process::id()));
        let file = folder.join("codes.json");
        assert_eq!(load(&file).unwrap(), Saved::default());
        assert!(!Saved::default().active());
        let mut saved = Saved::default();
        saved.codes.push(Code {
            code: ";mail".into(),
            text: "one\ntwo".into(),
        });
        save(&file, &saved).unwrap();
        assert_eq!(load(&file).unwrap(), saved);
        assert!(saved.active());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        fs::write(&file, b"{broken").unwrap();
        assert!(load(&file).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
