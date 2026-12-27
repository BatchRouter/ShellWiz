//! This system has no part that listens yet.

use super::list::Content;

#[derive(Clone)]
pub struct Listener;

impl Listener {
    pub fn start() -> Result<Self, String> {
        Err("Clipboard history is not available on this system.".into())
    }

    pub fn offer(&self, _: &Content) -> Result<(), String> {
        Ok(())
    }
}
