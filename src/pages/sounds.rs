//! The card for our own sounds.
use crate::{
    center::{self, Job},
    sounds::{self, Event},
};
use eframe::egui::{Ui, vec2};
use wiz_ui::{Button, Icon, settings::settings_card};

/// The ones worth hearing before the choice.
const HEARD: [(Event, &str); 8] = [
    (Event::Message, "Notification"),
    (Event::Warning, "Warning"),
    (Event::Problem, "Problem"),
    (Event::Connected, "Device connected"),
    (Event::Removed, "Device removed"),
    (Event::Volume, "Volume"),
    (Event::Hello, "Signing in"),
    (Event::Alarm, "Alarm"),
];

#[derive(Default)]
pub struct Sounds {
    chosen: Option<Option<bool>>,
    read: Job<Option<bool>>,
    change: Job<Result<(), String>>,
    listen: Job<Result<(), String>>,
    error: Option<String>,
}

impl Sounds {
    /// Whether the sounds of the system are others now.
    pub fn show(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        if let Some(chosen) = self.read.finished() {
            self.chosen = Some(chosen);
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.read.start(ui, sounds::chosen);
            changed = true;
        }
        if let Some(result) = self.listen.finished() {
            self.error = result.err();
        }
        if self.chosen.is_none() && !self.read.busy() {
            self.read.start(ui, sounds::chosen);
        }
        let Some(Some(before)) = self.chosen else {
            return changed;
        };
        let mut on = before;
        settings_card(ui, "Soft sounds", None, |ui| {
            if let Some(error) = &self.error {
                center::warning(ui, error);
            }
            let detail = "Quiet bells for notifications, devices and warnings. \
                          Turned off, the sounds from before come back.";
            center::row(ui, "Use soft sounds", detail, |ui| {
                center::switch(ui, &mut on, "Use soft sounds");
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(8., 8.);
                for (event, name) in HEARD {
                    let button = Button::secondary(Icon::Play, name);
                    if ui.add(button).clicked() && !self.listen.busy() {
                        self.error = None;
                        self.listen.start(ui, move || sounds::listen(event));
                    }
                }
            });
        });
        if on != before && !self.change.busy() {
            // Seen at once, also while the files are written.
            self.chosen = Some(Some(on));
            self.change.start(ui, move || sounds::choose(on));
        }
        changed
    }
}
