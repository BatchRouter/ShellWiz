//! Installed apps, folders and file search.
pub use crate::entry::{Entry, Kind};

pub fn apps() -> Vec<Entry> {
    Vec::new()
}

pub fn task_manager(_apps: &[Entry]) -> Option<&Entry> {
    None
}

pub fn places() -> Vec<Entry> {
    Vec::new()
}

pub fn launch(_entry: &Entry) -> Result<(), String> {
    Err("Opening apps is not available yet.".into())
}

pub fn file_search_available() -> bool {
    false
}

pub fn search_files(_query: &str, _superseded: impl Fn() -> bool) -> Result<Vec<Entry>, String> {
    Ok(Vec::new())
}

pub fn valid_path(entry: &Entry) -> bool {
    entry.path.is_absolute()
}
