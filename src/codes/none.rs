//! This system has no way to do it yet.

use super::store::Saved;

pub struct Listener;

impl Listener {
    pub fn start(_: &Saved) -> Result<Self, String> {
        Err("Short codes do not work on this system.".into())
    }
}

pub fn follow(_: &mut Option<Listener>) {}

pub fn supported() -> bool {
    false
}
