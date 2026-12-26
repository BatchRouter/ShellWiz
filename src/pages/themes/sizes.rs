//! The size of the text and the room between things.
use crate::{
    desktop::colors,
    model::{Model, Room, TextSize},
    sketch,
};
use eframe::egui::{RichText, Ui};
use wiz_ui::{pictures, settings::settings_card};

pub(super) fn show(ui: &mut Ui, m: &mut Model) {
    text(ui, m);
    room(ui, m);
}

fn text(ui: &mut Ui, m: &mut Model) {
    settings_card(ui, "Text size", None, |ui| {
        let choices = [
            (TextSize::Small, "Small"),
            (TextSize::Normal, "Normal"),
            (TextSize::Large, "Large"),
            (TextSize::Largest, "Very large"),
        ];
        let now = crate::sizes::text(ui.ctx());
        let value = &mut m.appearance.text_size;
        let answer = pictures(ui, "Text size", value, &choices, |painter, place, size| {
            // The fonts are scaled already, so this takes that out again.
            sketch::letters(painter, place, size.factor() / now, colors().text);
        });
        crate::mark::show(ui, "", "Text size", answer.rect);
        let note = "A larger size for the text of all apps counts already.";
        ui.label(RichText::new(note).small().color(colors().muted));
    });
}

fn room(ui: &mut Ui, m: &mut Model) {
    let label = "Room between things";
    settings_card(ui, label, None, |ui| {
        let choices = [
            (Room::Compact, "Compact"),
            (Room::Normal, "Normal"),
            (Room::Roomy, "Roomy"),
        ];
        let value = &mut m.appearance.room;
        let answer = pictures(ui, label, value, &choices, |painter, place, room| {
            sketch::rows(painter, place, room.factor(), colors());
        });
        crate::mark::show(ui, "", label, answer.rect);
    });
}
