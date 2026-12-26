//! This system handles a connected device itself, so there is no card for it.
use super::Apps;
use eframe::egui::Ui;

#[derive(Default)]
pub struct Card;

impl Apps {
    pub(super) fn read_media(&mut self, _: &Ui) {}
    pub(super) fn take_media(&mut self) {}
    pub(super) fn media_card(&mut self, _: &mut Ui) {}
}
