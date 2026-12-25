//! Snaps the app window that was used last.
pub use crate::layouts::Command;
use crate::{layouts::Bounds, wm};
use eframe::egui;
pub use wm::Place;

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

    /// The free part of the display that a window is on. A window of another
    /// workspace has none.
    pub fn free_around(&self, id: isize, _pid: u32) -> Option<Bounds> {
        let windows = wm::get();
        let now = windows.workspaces().0;
        let window = windows
            .windows()
            .into_iter()
            .find(|window| window.id == id)?;
        let here = window.workspace.is_none_or(|on| on == now);
        here.then(|| windows.free_around(id)).flatten()
    }

    pub fn place_of(&self, id: isize, _pid: u32) -> Option<Place> {
        wm::get().place_of(id)
    }

    pub fn fill(&self, id: isize, _pid: u32, area: Bounds) -> Result<(), String> {
        let maximized = false;
        wm::get().put(id, Place { area, maximized })
    }

    pub fn put_back(&self, id: isize, _pid: u32, place: Place) -> Result<(), String> {
        wm::get().put(id, place)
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
