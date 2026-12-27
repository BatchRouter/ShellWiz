//! Systems that have no official way to change the mouse pointer.
use super::{Kind, Rgb, Status};

pub fn read() -> Option<Status> {
    None
}

pub fn choose(_: Option<(Kind, Rgb)>) -> Result<(), String> {
    Err("The mouse pointer cannot be changed here.".into())
}
