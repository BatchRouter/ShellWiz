//! When the screen locks, and what it shows.
use eframe::egui::Ui;

#[derive(Default)]
pub struct LockScreen;

impl LockScreen {
    pub fn show(&mut self, ui: &mut Ui) {
        ui.weak("This page is not ready yet.");
    }
}
