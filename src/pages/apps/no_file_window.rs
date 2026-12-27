//! This system opens its own window for this in other apps, so there is no switch.
use super::Apps;
use eframe::egui::Ui;

impl Apps {
    pub(super) fn read_window(&mut self, _: &Ui) {}
    pub(super) fn take_window(&mut self) {}
    pub(super) fn window_row(&mut self, _: &mut Ui) {}
}
