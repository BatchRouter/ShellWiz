//! Which tiles are shown and in what order, in `quick.json`.
use super::Kind;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

#[derive(Default, Serialize, Deserialize)]
struct Stored {
    #[serde(default)]
    order: Vec<String>,
    #[serde(default)]
    hidden: Vec<String>,
}

/// Every tile has its place here, also one that is removed or that this
/// computer cannot do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    order: Vec<Kind>,
    hidden: Vec<Kind>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            order: Kind::ALL.to_vec(),
            hidden: Vec::new(),
        }
    }
}

impl Layout {
    /// The tiles on the panel.
    pub fn shown(&self, can: impl Fn(Kind) -> bool) -> Vec<Kind> {
        let shown = |kind: &Kind| can(*kind) && !self.hidden.contains(kind);
        self.order.iter().copied().filter(shown).collect()
    }

    /// The tiles that can be added.
    pub fn offered(&self, can: impl Fn(Kind) -> bool) -> Vec<Kind> {
        let offered = |kind: &Kind| can(*kind) && self.hidden.contains(kind);
        self.order.iter().copied().filter(offered).collect()
    }

    pub fn remove(&mut self, kind: Kind) {
        if !self.hidden.contains(&kind) {
            self.hidden.push(kind);
        }
    }

    pub fn add(&mut self, kind: Kind) {
        self.hidden.retain(|hidden| *hidden != kind);
        self.order.retain(|placed| *placed != kind);
        self.order.push(kind);
    }

    /// Puts `kind` where `target` is now.
    pub fn move_to(&mut self, kind: Kind, target: Kind) {
        let place = |order: &[Kind], wanted| order.iter().position(|kind| *kind == wanted);
        let (Some(from), Some(to)) = (place(&self.order, kind), place(&self.order, target)) else {
            return;
        };
        self.order.remove(from);
        self.order.insert(to, kind);
    }

    /// Moves a shown tile by so many places among the shown ones.
    pub fn move_by(&mut self, kind: Kind, step: isize, can: impl Fn(Kind) -> bool) {
        let shown = self.shown(can);
        let Some(from) = shown.iter().position(|shown| *shown == kind) else {
            return;
        };
        let to = from.saturating_add_signed(step).min(shown.len() - 1);
        self.move_to(kind, shown[to]);
    }

    /// Names that are not known are skipped, and tiles that are not named come
    /// last.
    fn from_stored(stored: &Stored) -> Self {
        let kind = |key: &String| Kind::ALL.into_iter().find(|kind| kind.key() == key);
        let mut order: Vec<Kind> = Vec::new();
        for kind in stored.order.iter().filter_map(kind).chain(Kind::ALL) {
            if !order.contains(&kind) {
                order.push(kind);
            }
        }
        Self {
            order,
            hidden: stored.hidden.iter().filter_map(kind).collect(),
        }
    }

    /// An unreadable file is kept aside and the defaults are used.
    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = fs::read(path) else {
            return Self::default();
        };
        match serde_json::from_slice(&bytes) {
            Ok(stored) => Self::from_stored(&stored),
            Err(_) => {
                let _ = fs::write(path.with_extension("unreadable.json"), bytes);
                Self::default()
            }
        }
    }

    pub fn store(&self, path: &Path) -> io::Result<()> {
        let keys = |kinds: &[Kind]| kinds.iter().map(|kind| kind.key().to_owned()).collect();
        let stored = Stored {
            order: keys(&self.order),
            hidden: keys(&self.hidden),
        };
        let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let bytes = serde_json::to_vec_pretty(&stored)?;
        let draft = path.with_extension(format!("{}.tmp", std::process::id()));
        let written = fs::File::create(&draft)
            .and_then(|mut file| file.write_all(&bytes).and_then(|()| file.sync_data()))
            .and_then(|()| fs::rename(&draft, path));
        if written.is_err() {
            let _ = fs::remove_file(&draft);
        }
        written
    }
}

pub fn path() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|directory| directory.join("quick.json"))
}
