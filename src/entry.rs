//! Items that Start can show and open, shared by every system's catalog.
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub label: String,
    /// A program, shortcut or `.desktop` file that identifies the item.
    pub path: PathBuf,
    pub kind: Kind,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    App,
    Folder,
    File,
}
