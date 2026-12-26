//! How other apps look.
#[path = "../linux/pages/look.rs"]
mod native;

use crate::{
    center::{self, Job},
    desktop::switch_row,
};
use eframe::egui::{ComboBox, Ui};
use native::{Change, Choice, Status};
use wiz_ui::settings::settings_card;

#[derive(Default)]
pub struct Look {
    status: Option<Option<Status>>,
    read: Job<Option<Status>>,
    change: Job<Result<(), String>>,
    error: Option<String>,
}

impl Look {
    pub fn show(&mut self, ui: &mut Ui) {
        if let Some(status) = self.read.finished() {
            self.status = Some(status);
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.read.start(ui, native::read);
        }
        if self.status.is_none() && !self.read.busy() {
            self.read.start(ui, native::read);
        }
        let Some(Some(status)) = self.status.clone() else {
            return;
        };
        let mut change = None;
        settings_card(ui, "Other apps", None, |ui| {
            if let Some(error) = &self.error {
                center::warning(ui, error);
            }
            let mut matching = status.matching;
            switch_row(ui, "Use these colors in other apps", &mut matching);
            if matching != status.matching {
                change = Some(Change::Matching(matching));
            }
            center::muted(
                ui,
                "Changes title bars and apps that follow the system. Browsers and some other apps draw their own.",
            );
            if cfg!(target_os = "linux") {
                center::muted(
                    ui,
                    "Turn this on here, then sign out and in, for apps made with Qt too. Some of them keep their own colors.",
                );
            }
            if !status.matching
                && let Some(name) = pick(ui, "App theme", &status.apps)
            {
                change = Some(Change::Apps(name));
            }
            if let Some(name) = pick(ui, "Icons", &status.icons) {
                change = Some(Change::Icons(name));
            }
            if let Some(name) = pick(ui, "Pointer", &status.pointer) {
                change = Some(Change::Pointer(name));
            }
            if let Some(scheme) = &status.scheme {
                center::row(ui, "Websites and apps", "", |ui| {
                    for (value, label) in [
                        ("default", "Decide themselves"),
                        ("prefer-light", "Light"),
                        ("prefer-dark", "Dark"),
                    ] {
                        let mut current = scheme.as_str();
                        if wiz_ui::radio_value(ui, &mut current, value, label).changed() {
                            change = Some(Change::Scheme(value));
                        }
                    }
                });
            }
        });
        if let Some(change) = change
            && !self.change.busy()
        {
            self.change.start(ui, move || native::apply(change));
        }
    }
}

/// The name that was chosen just now.
fn pick(ui: &mut Ui, label: &'static str, choice: &Choice) -> Option<String> {
    let mut chosen = None;
    center::row(ui, label, "", |ui| {
        ComboBox::from_id_salt(label)
            .selected_text(&choice.current)
            .show_ui(ui, |ui| {
                for name in &choice.names {
                    if ui.selectable_label(*name == choice.current, name).clicked()
                        && *name != choice.current
                    {
                        chosen = Some(name.clone());
                    }
                }
            });
    });
    chosen
}
