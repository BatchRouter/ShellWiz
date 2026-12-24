//! Snaps the app window that was used last.
pub use crate::layouts::Command;
use crate::wm;
use eframe::egui;

#[derive(Default)]
pub struct Snap {
    recent: isize,
}

impl Snap {
    /// The app window that a snap command would move.
    pub fn target(&self) -> Result<isize, String> {
        if self.recent == 0 {
            Err("Activate an app window before using Snap.".into())
        } else {
            Ok(self.recent)
        }
    }

    pub fn command(&mut self, command: Command) -> Result<(), String> {
        wm::get().snap(self.target()?, command)
    }

    /// Remembers the active app window, because the picker takes the focus.
    /// The window manager has its own snapping for title bar drags.
    pub fn update(&mut self, _ctx: &egui::Context, _auto_drag: bool) -> Option<String> {
        let active = wm::get().active();
        if active != 0 && !crate::native::shared_bar(active) {
            self.recent = active;
        }
        None
    }
}
