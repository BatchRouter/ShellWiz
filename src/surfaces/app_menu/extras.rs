//! The tasks and recent files of an app, read away from the screen.
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use eframe::egui;
use wiz_ui::CONTROL_HEIGHT;

use super::DIVIDER;

#[derive(Default)]
pub(super) struct Extras {
    /// Names and ids of the tasks of the app.
    pub(super) tasks: Vec<(String, String)>,
    pub(super) recent: Vec<PathBuf>,
}

impl Extras {
    /// What these rows add to the menu, with a line under each kind.
    pub(super) fn height(&self) -> f32 {
        let rows = self.tasks.len() + self.recent.len();
        let lines = usize::from(!self.tasks.is_empty()) + usize::from(!self.recent.is_empty());
        rows as f32 * CONTROL_HEIGHT + lines as f32 * DIVIDER
    }
}

#[derive(Default)]
pub(super) struct Reading {
    asked: bool,
    found: Arc<OnceLock<Extras>>,
}

impl Reading {
    /// Reads once for the app of this launcher.
    pub(super) fn start(&mut self, ctx: &egui::Context, path: &std::path::Path) {
        if std::mem::replace(&mut self.asked, true) {
            return;
        }
        let (found, path, ctx) = (self.found.clone(), path.to_owned(), ctx.clone());
        std::thread::spawn(move || {
            let _ = found.set(read(&path));
            ctx.request_repaint();
        });
    }

    pub(super) fn get(&self) -> Option<&Extras> {
        self.found.get()
    }
}

#[cfg(target_os = "linux")]
fn read(path: &std::path::Path) -> Extras {
    let (tasks, recent) = crate::catalog::menu_extras(path);
    Extras { tasks, recent }
}

#[cfg(not(target_os = "linux"))]
fn read(_path: &std::path::Path) -> Extras {
    Extras::default()
}
