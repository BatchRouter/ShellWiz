//! Which icons the taskbar, Start and the desktop use.
use super::Shown;
use eframe::egui::{Sense, Ui, Vec2};
use wiz_ui::settings::settings_card;

pub const PAGE: super::Page = super::Page {
    id: "icons",
    title: "Icons",
    words: "taskbar appearance sunset native defaults files folders start applications icons",
    rows: &[],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    let m = &mut *shown.model;
    settings_card(
        ui,
        "Icon style",
        Some("Applies to the taskbar, Start, search, tray apps and separate desktop."),
        |ui| {
            wiz_ui::radio_value(ui, &mut m.appearance.sunset_icons, true, "Wiz Sunset");
            ui.horizontal_wrapped(|ui| {
                for id in [
                    "explorer",
                    "photos",
                    "calculator",
                    "terminal",
                    "paint",
                    "settings",
                    "folder-downloads",
                    "file-pdf",
                ] {
                    let (area, _) = ui.allocate_exact_size(Vec2::splat(28.), Sense::hover());
                    crate::sunset::paint(ui.painter(), area, id);
                }
            });
            wiz_ui::radio_value(
                ui,
                &mut m.appearance.sunset_icons,
                false,
                if cfg!(windows) {
                    "Windows defaults"
                } else {
                    "System defaults"
                },
            );
        },
    );
    ui.label("Wiz Sunset keeps the original artwork for other apps and adds a tinted background.");
}
