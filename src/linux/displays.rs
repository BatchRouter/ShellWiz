//! Displays that can show a taskbar.
use crate::{native::RECT, wm};

#[derive(Clone)]
pub struct Display {
    /// Connector name, such as `eDP-1`.
    pub device: String,
    pub bounds: RECT,
    pub primary: bool,
    pub tray: isize,
    pub dpi: u32,
}

pub fn all() -> Result<Vec<Display>, String> {
    wm::get().displays()
}
