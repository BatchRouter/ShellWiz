//! Every test has a made-up folder of its own and never looks at a real one.
use super::{
    Group, Item, Kind, Places, Running, fsx, scan,
    store::{self, Back, Cleaned},
};
use std::{
    ffi::OsStr,
    fs,
    os::unix::{ffi::OsStrExt, fs::symlink},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize},
};

mod rounds;
mod rules;
mod trash;

const DAY: i64 = 86_400;

struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("shellwiz-clean-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Self(root.canonicalize().unwrap())
    }

    fn places(&self) -> Places {
        let at = |path: &str| self.0.join(path);
        Places::new(
            &self.0,
            &at(".cache"),
            &at(".config"),
            &at(".local/share"),
            &at(".local/state"),
        )
        .unwrap()
    }

    fn file(&self, path: impl AsRef<Path>, text: &str) -> PathBuf {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    fn read(&self, path: impl AsRef<Path>) -> Option<String> {
        fs::read_to_string(self.0.join(path)).ok()
    }

    /// A look so much later that the files of the test are old.
    fn look(&self, days: i64) -> Vec<Group> {
        scan(&self.places(), later(days), &Running::default())
    }

    fn clean(&self, items: &[Item], now: i64) -> Cleaned {
        let moving: Vec<_> = items.iter().collect();
        store::clean(
            &self.places(),
            &moving,
            &[],
            now,
            Running::default,
            &AtomicBool::new(false),
            &AtomicUsize::new(0),
        )
        .unwrap()
    }
}

fn later(days: i64) -> i64 {
    super::now() + days * DAY
}

/// The paths of one kind of group.
fn found(groups: &[Group], kind: Kind) -> Vec<String> {
    let mut paths: Vec<_> = groups
        .iter()
        .filter(|group| group.kind == kind)
        .flat_map(|group| &group.items)
        .map(|item| item.shown.to_string_lossy().into_owned())
        .collect();
    paths.sort();
    paths
}

fn items(groups: Vec<Group>) -> Vec<Item> {
    groups.into_iter().flat_map(|group| group.items).collect()
}
