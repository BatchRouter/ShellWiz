//! Display language and regional formats.
#[path = "../linux/pages/language.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::{ComboBox, Ui};
use native::{Choice, Locale, Status};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

const READ_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Language {
    status: Option<Result<Status, String>>,
    read: Job<Result<Status, String>>,
    last_read: Option<Instant>,
    change: Job<Result<(), String>>,
    error: Option<String>,
    /// Something was saved, so a new sign-in is due.
    saved: bool,
    /// The rarely used choices are open.
    more: bool,
}

#[derive(Clone)]
enum Change {
    Mine(Choice),
    System(Choice),
}

impl Language {
    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let status = match &self.status {
            Some(Ok(status)) => status.clone(),
            Some(Err(error)) => return center::muted(ui, error),
            None => return center::waiting(ui, "Reading the installed languages"),
        };
        if self.change.busy() {
            center::waiting(ui, "Saving. The system may ask for your password.");
        } else if let Some(error) = &self.error {
            center::warning(ui, error);
        }
        let mut change = None;
        ui.add_enabled_ui(!self.change.busy(), |ui| {
            self.mine(ui, &status, &mut change);
            system(ui, &status, &mut change);
        });
        if let Some(change) = change {
            self.error = None;
            self.saved = matches!(change, Change::Mine(_));
            self.change.start(ui, move || match change {
                Change::Mine(choice) => native::set_mine(&choice),
                Change::System(choice) => native::set_system(&choice),
            });
        }
    }

    fn update(&mut self, ui: &Ui) {
        if let Some(status) = self.read.finished() {
            self.status = Some(status);
        }
        if let Some(result) = self.change.finished() {
            self.saved &= result.is_ok();
            self.error = result.err();
            self.last_read = None;
        }
        if !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            self.read.start(ui, native::read);
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);
    }

    fn mine(&mut self, ui: &mut Ui, status: &Status, change: &mut Option<Change>) {
        settings_card(ui, "Your language", None, |ui| {
            let mut choice = status.mine.clone();
            choose(
                ui,
                "Display language",
                &status.locales,
                &mut choice.language,
            );
            let mut formats = choice.formats.clone();
            choose(
                ui,
                "Dates, numbers and money",
                &status.locales,
                &mut formats,
            );
            choice.set_formats(formats);
            if let Some(preview) = &status.preview {
                for (label, value) in [
                    ("Date and time", &preview.date),
                    ("Number", &preview.number),
                    ("Money", &preview.money),
                ] {
                    center::row(ui, label, "", |ui| ui.label(value));
                }
            }
            center::muted(
                ui,
                if self.saved {
                    "Saved. Sign out and in again to see it."
                } else {
                    "Changes show the next time you sign in."
                },
            );
            let label = if self.more {
                "Fewer options"
            } else {
                "More options"
            };
            if ui.add(Button::quiet(Icon::ChevronDown, label)).clicked() {
                self.more = !self.more;
            }
            if self.more {
                choose(
                    ui,
                    "Dates and time only",
                    &status.locales,
                    &mut choice.times,
                );
            }
            if choice != status.mine {
                *change = Some(Change::Mine(choice));
            }
        });
    }
}

fn system(ui: &mut Ui, status: &Status, change: &mut Option<Change>) {
    let Some(system) = &status.system else {
        return;
    };
    settings_card(ui, "The whole computer", None, |ui| {
        let detail = format!(
            "Now {}, formats as in {}",
            name(&status.locales, &system.language),
            name(&status.locales, &system.formats),
        );
        let differs = *system != status.mine;
        if center::row(ui, "Sign-in screen and new accounts", &detail, |ui| {
            ui.add_enabled(differs, Button::secondary(Icon::Check, "Use mine"))
                .clicked()
        }) {
            *change = Some(Change::System(status.mine.clone()));
        }
    });
}

fn name<'a>(locales: &'a [Locale], id: &'a str) -> &'a str {
    locales
        .iter()
        .find(|locale| locale.id == id)
        .map_or(id, |locale| &locale.name)
}

fn choose(ui: &mut Ui, label: &str, locales: &[Locale], chosen: &mut String) {
    center::row(ui, label, "", |ui| {
        ComboBox::from_id_salt(label)
            .width(280.)
            .selected_text(name(locales, chosen).to_owned())
            .show_ui(ui, |ui| {
                for locale in locales {
                    ui.selectable_value(chosen, locale.id.clone(), &locale.name);
                }
            });
    });
}
