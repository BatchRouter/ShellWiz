//! Keys for everything, and what they start.
use super::Shown;
use crate::{Action, desktop::switch_row};
use eframe::egui::Ui;
use wiz_ui::settings::settings_card;

pub const PAGE: super::Page = super::Page {
    id: "shortcuts",
    title: "Shortcuts",
    words: "keyboard hotkey shortcut keywiz searchwiz file results index window snap layout suggestions short codes text snippets abbreviation",
    rows: &[],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    #[cfg(target_os = "linux")]
    shown.state::<super::shortcut_keys::Shortcuts>().show(ui);
    #[cfg(not(target_os = "linux"))]
    settings_card(
        ui,
        "Keyboard shortcuts",
        Some("Change shortcuts and check for conflicts in KeyWiz."),
        |ui| {
            if ui.button("Open KeyWiz").clicked() {
                shown.action = Some(Action::KeyWiz);
            }
        },
    );
    settings_card(ui, "SearchWiz", None, |ui| {
        if shown.model.file_search {
            switch_row(ui, "SearchWiz file results", &mut shown.model.indexed);
            ui.weak("Search the local filename index in Start.");
        } else {
            ui.weak("Install SearchWiz to include file results in Start.");
        }
    });
    if cfg!(windows) && shown.model.shared {
        settings_card(
            ui,
            "Window snapping",
            Some("Asks for layouts without suggestions for the next window."),
            |ui| {
                if ui.button("Windows snap settings").clicked() {
                    shown.action = Some(Action::Multitasking);
                }
            },
        );
    }
    shown.state::<crate::codes::Card>().show(ui);
}
