//! What somebody decided about results: folders that are left out, and results
//! that stay at the top. Unlike what was counted, only a person removes these.
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// A result that comes first whenever it matches.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// What `learned::key` calls it.
    pub key: String,
    /// What Settings calls it.
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    pub left_out: Vec<PathBuf>,
    pub kept: Vec<Kept>,
    /// The row that offers a faster file search was turned down.
    pub no_offer: bool,
}

/// One change.
#[derive(Clone, Debug)]
pub enum Change {
    LeaveOut(PathBuf),
    LookAgain(PathBuf),
    Keep(Kept),
    Unkeep(String),
    NoOffer,
    OfferAgain,
}

impl Rules {
    fn change(&mut self, change: &Change) {
        match change {
            Change::LeaveOut(folder) => {
                if !self.left_out.contains(folder) {
                    self.left_out.push(folder.clone());
                }
            }
            Change::LookAgain(folder) => self.left_out.retain(|other| other != folder),
            Change::Keep(kept) => {
                if !self.keeps(&kept.key) {
                    self.kept.push(kept.clone());
                }
            }
            Change::Unkeep(key) => self.kept.retain(|kept| kept.key != *key),
            Change::NoOffer => self.no_offer = true,
            Change::OfferAgain => self.no_offer = false,
        }
    }

    pub fn keeps(&self, key: &str) -> bool {
        self.kept.iter().any(|kept| kept.key == key)
    }

    /// Whether a file or folder is one of the left-out folders or lies in one.
    /// Whole names are compared, so `foo` does not hide `foobar`.
    pub fn hides(&self, path: &Path) -> bool {
        self.left_out.iter().any(|folder| path.starts_with(folder))
    }
}

static RULES: Mutex<Option<Arc<Rules>>> = Mutex::new(None);

fn file() -> Option<PathBuf> {
    // Tests must not touch the file of whoever runs them.
    if cfg!(test) {
        return None;
    }
    shellwiz::settings_dir().map(|folder| folder.join("search-rules.json"))
}

fn load(path: &Path) -> Rules {
    let bytes = fs::read(path).unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn remember(rules: Rules) {
    if let Ok(mut known) = RULES.lock() {
        *known = Some(Arc::new(rules));
    }
}

/// The rules as last read. Never reads, so it can be asked while drawing.
pub fn shown() -> Arc<Rules> {
    let known = RULES.lock().ok().and_then(|known| known.clone());
    known.unwrap_or_default()
}

/// Reads the file again. Not for the screen's thread.
pub fn read() -> Arc<Rules> {
    if let Some(path) = file() {
        let _one = super::WRITING.lock();
        remember(load(&path));
    }
    shown()
}

/// Shows the change at once and saves it away from the screen. The answer
/// comes when it is saved, or not.
pub fn apply(change: Change, done: impl FnOnce(Result<(), String>) + Send + 'static) {
    let mut rules = (*shown()).clone();
    rules.change(&change);
    remember(rules);
    let Some(path) = file() else { return };
    std::thread::spawn(move || {
        let Ok(_one) = super::WRITING.lock() else {
            return;
        };
        // Another window may have changed other rules meanwhile.
        let mut rules = load(&path);
        rules.change(&change);
        let saved = super::store(&path, &rules)
            .map_err(|error| format!("The change could not be saved. {error}."));
        if saved.is_ok() {
            remember(rules);
        }
        done(saved);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_left_out_folder_hides_what_is_in_it_and_nothing_beside_it() {
        let mut rules = Rules::default();
        rules.change(&Change::LeaveOut("/a/foo".into()));
        for hidden in ["/a/foo", "/a/foo/x", "/a/foo/deep/er/y"] {
            assert!(rules.hides(Path::new(hidden)), "{hidden}");
        }
        for shown in ["/a/foobar", "/a/foobar/x", "/a/fo", "/a", "/b/a/foo"] {
            assert!(!rules.hides(Path::new(shown)), "{shown}");
        }
        rules.change(&Change::LookAgain("/a/foo".into()));
        assert!(!rules.hides(Path::new("/a/foo/x")));
    }

    #[test]
    fn nothing_is_kept_twice_and_each_can_be_undone() {
        let mut rules = Rules::default();
        let kept = Kept {
            key: "/a".into(),
            name: "A".into(),
        };
        for _ in 0..2 {
            rules.change(&Change::Keep(kept.clone()));
            rules.change(&Change::LeaveOut("/b".into()));
        }
        assert_eq!((rules.kept.len(), rules.left_out.len()), (1, 1));
        assert!(rules.keeps("/a"));
        rules.change(&Change::Unkeep("/a".into()));
        assert!(!rules.keeps("/a"));
        rules.change(&Change::NoOffer);
        assert!(rules.no_offer);
        rules.change(&Change::OfferAgain);
        assert!(!rules.no_offer);
    }

    #[test]
    fn what_cannot_be_read_is_no_rule() {
        for text in ["", "[1]", r#"{"left_out":3}"#] {
            let rules: Rules = serde_json::from_str(text).unwrap_or_default();
            assert_eq!(rules, Rules::default(), "{text}");
        }
    }
}
