//! Only the taskbar's own battery sign is known on this system.
use super::Read;

pub fn read() -> Read {
    Read::default()
}

pub fn set_mode(_: &str) -> Result<(), ()> {
    Err(())
}
