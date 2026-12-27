//! A list of everything that a corner of the screen or a swipe can start.
use crate::commands::{self, Starts};
use eframe::egui::Ui;
use wiz_ui::Dropdown;

pub fn show(ui: &mut Ui, label: &str, starts: &mut Starts, width: f32) {
    let choices: Vec<_> = std::iter::once((Starts::NOTHING, "Nothing"))
        .chain(commands::harmless().map(|command| (Starts(Some(command)), command.title)))
        .collect();
    ui.add(Dropdown::new(label, starts, &choices).width(width));
}
