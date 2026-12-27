//! Systems that have no official way to change their sounds.
use super::Event;

pub fn chosen() -> Option<bool> {
    None
}

pub fn choose(_: bool) -> Result<(), String> {
    Err("The sounds cannot be changed here.".into())
}

pub fn listen(_: Event) -> Result<(), String> {
    Err("Sounds cannot be played here.".into())
}
