//! How windows and workspaces behave.
use super::Shown;
use crate::desktop::switch_row;
use eframe::egui::Ui;
use wiz_ui::settings::settings_card;

pub const PAGE: super::Page = super::Page {
    id: "multitasking",
    title: "Windows & workspaces",
    words: "title bar buttons snap assist tiling focus alt tab switcher corners hot effects animations placement",
    rows: &["Offer the other windows for the free side"],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    settings_card(ui, "A window on one side of the screen", None, |ui| {
        let assist = &mut shown.model.appearance.snap_assist;
        switch_row(ui, "Offer the other windows for the free side", assist);
    });
    shown.options_page(ui, "This desktop does not have more of these settings.");
}
