//! Tray icons of running apps.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key(String);

pub(super) struct Item {
    pub name: String,
    pub key: Key,
    pub enabled: bool,
}

pub(super) fn read() -> Result<Vec<Item>, String> {
    Ok(Vec::new())
}

pub(super) fn act(_key: &Key, _context: bool) -> Result<(), String> {
    Err("The tray app is no longer available.".into())
}
