//! Other apps' players cannot be asked on this system yet.
use super::{Command, Player};

pub fn read() -> Vec<Player> {
    Vec::new()
}

pub fn press(_: &str, _: Command) -> Result<(), ()> {
    Err(())
}
