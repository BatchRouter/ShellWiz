//! What was used last, and the skin tone. One small file.

use serde::{Deserialize, Serialize};
use std::{fs, io, io::Read, path::Path};

const MOST: usize = 32;
/// Far more than the file ever holds.
const LONGEST: u64 = 8 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Used {
    /// 0 is without a tone.
    pub tone: u8,
    /// The newest first, without tones.
    pub signs: Vec<String>,
}

impl Used {
    pub fn add(&mut self, sign: &str) {
        self.signs.retain(|old| old != sign);
        self.signs.insert(0, sign.into());
        self.signs.truncate(MOST);
    }

    /// Nothing is used when the file is missing or damaged.
    pub fn load(path: &Path) -> Self {
        let mut text = String::new();
        let read =
            fs::File::open(path).and_then(|file| file.take(LONGEST).read_to_string(&mut text));
        if read.is_err() {
            return Self::default();
        }
        let mut used: Self = serde_json::from_str(&text).unwrap_or_default();
        used.signs.truncate(MOST);
        used
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let beside = path.with_extension("new");
        fs::write(&beside, serde_json::to_vec(self)?)?;
        fs::rename(&beside, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_comes_first_and_only_once() {
        let mut used = Used::default();
        for sign in ["a", "b", "a"] {
            used.add(sign);
        }
        assert_eq!(used.signs, ["a", "b"]);
        for number in 0..40 {
            used.add(&number.to_string());
        }
        assert_eq!(used.signs.len(), MOST);
        assert_eq!(used.signs[0], "39");
    }

    #[test]
    fn it_survives_the_file_and_a_damaged_one() {
        let path = std::env::temp_dir().join(format!("emoji-used-{}", std::process::id()));
        let mut used = Used {
            tone: 2,
            ..Used::default()
        };
        used.add("€");
        used.save(&path).unwrap();
        assert_eq!(Used::load(&path), used);
        fs::write(&path, "{broken").unwrap();
        assert_eq!(Used::load(&path), Used::default());
        fs::remove_file(&path).unwrap();
    }
}
