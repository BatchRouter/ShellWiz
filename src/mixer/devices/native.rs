//! The default devices cannot be chosen on this system yet.
use super::{Devices, Side};

pub fn read() -> Devices {
    Devices::default()
}

pub fn set(_: Side, _: &str) -> Result<(), ()> {
    Err(())
}
