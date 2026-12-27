//! Only the taskbar's own battery sign is known on this system.
use super::{Busy, Read};

#[derive(Default)]
pub struct Watch(());

impl Watch {
    pub fn look(&mut self) -> Option<Vec<Busy>> {
        None
    }
}

pub fn read() -> Read {
    Read::default()
}

pub fn set_mode(_: &str) -> Result<(), ()> {
    Err(())
}
