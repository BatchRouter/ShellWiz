//! Default apps, startup apps and installed apps.
use eframe::egui::Ui;

#[derive(Default)]
pub struct Apps;

impl Apps {
    pub fn show(&mut self, ui: &mut Ui) {
        ui.weak("This page is not ready yet.");
    }
}
