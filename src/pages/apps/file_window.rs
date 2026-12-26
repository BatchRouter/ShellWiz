//! The switch for our open and save window in other apps.
use super::{Apps, Place, native};
use crate::center::{self, Job};
use eframe::egui::Ui;

#[derive(Default)]
pub struct Card {
    job: Job<(bool, bool)>,
    /// Whether it can be turned on, and whether it is.
    now: Option<(bool, bool)>,
}

impl Apps {
    pub(super) fn read_window(&mut self, ui: &Ui) {
        self.window.job.start(ui, native::file_window);
    }

    pub(super) fn take_window(&mut self) {
        if let Some(state) = self.window.job.finished() {
            self.window.now = Some(state);
        }
    }

    /// In our own session the window is always ours.
    pub(super) fn window_row(&mut self, ui: &mut Ui) {
        let Some((can, mut on)) = self.window.now.filter(|_| !crate::session::own()) else {
            return;
        };
        let name = "Use our open and save window in other apps";
        if !can {
            let detail = "This copy cannot do it here. The installed package can.";
            return center::row(ui, name, detail, |_| {});
        }
        let detail = "Apps that ask the desktop for one show it after you sign in again.";
        let changed = center::row(ui, name, detail, |ui| {
            let before = on;
            center::switch(ui, &mut on, name);
            on != before
        });
        if changed && !self.change.busy() {
            self.window.now = Some((can, on));
            self.save(ui, Place::Defaults, move || native::use_file_window(on));
        }
    }
}
