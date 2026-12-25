//! What Start itself shows.
#[cfg(target_os = "linux")]
use crate::desktop::switch_row;
use crate::{
    model::{Appearance, Launcher, StartSize},
    sketch::{self, Part},
};
use eframe::egui::Ui;
use wiz_ui::{pictures, settings::settings_card};

pub(super) fn size(ui: &mut Ui, look: &mut Appearance) {
    let hint = "The launcher in the middle has a size of its own.";
    settings_card(ui, "Start size", Some(hint), |ui| {
        let now = *look;
        let sizes = [
            (StartSize::Compact, "Compact"),
            (StartSize::Normal, "Normal"),
            (StartSize::Full, "Full screen"),
        ];
        ui.add_enabled_ui(look.launcher == Launcher::Start, |ui| {
            let answer = pictures(ui, "Start size", &mut look.start_size, &sizes, {
                |painter, place, &start_size| {
                    let shown = Appearance {
                        start_size,
                        launcher: Launcher::Start,
                        ..now
                    };
                    sketch::paint(painter, place, &shown, Part::Apps);
                }
            });
            crate::mark::show(ui, "", "Start size", answer.rect);
        });
    });
}

#[cfg(target_os = "linux")]
pub(super) fn recent(ui: &mut Ui, look: &mut Appearance) {
    let hint = "Apps installed in the last seven days and files used last, below the pinned apps.";
    settings_card(ui, "Recent", Some(hint), |ui| {
        let before = look.show_recent;
        switch_row(ui, "Show recent apps and files", &mut look.show_recent);
        // Switched off, what was removed from the list goes too.
        if before && !look.show_recent {
            std::thread::spawn(crate::surfaces::forget_recent);
        }
    });
}
