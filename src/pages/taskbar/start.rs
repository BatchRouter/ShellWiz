//! What Start itself shows.
#[cfg(target_os = "linux")]
use crate::{desktop::switch_row, model::Appearance};
#[cfg(target_os = "linux")]
use eframe::egui::Ui;
#[cfg(target_os = "linux")]
use wiz_ui::settings::settings_card;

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
