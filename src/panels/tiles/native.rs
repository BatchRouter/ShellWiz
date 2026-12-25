//! These switches cannot be asked on this system yet, so there are no tiles.
use super::{Kind, Read, State};
use std::collections::HashMap;

pub fn read() -> HashMap<Kind, Read> {
    HashMap::new()
}

pub fn set(_: Kind, _: State) -> Result<(), String> {
    Err("This system does not offer that switch here.".into())
}
