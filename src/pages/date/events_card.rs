//! The calendar files and the reminder, on the page of the clock.
use crate::{
    center::{self, Job},
    events::{self, MOST_FILES, Settings},
};
use eframe::egui::Ui;
use std::path::PathBuf;
use wiz_ui::{Button, Icon, settings::settings_card};

#[derive(Default)]
pub struct Card {
    settings: Option<Settings>,
    read: Job<Settings>,
    write: Job<bool>,
    pick: Job<Result<Option<PathBuf>, &'static str>>,
    #[cfg(not(target_os = "linux"))]
    typed: String,
    error: Option<&'static str>,
}

/// Adds a file once, while there is room.
fn add(files: &mut Vec<PathBuf>, file: PathBuf) -> Result<(), &'static str> {
    if !file.is_file() {
        Err("There is no file there.")
    } else if files.contains(&file) {
        Err("That file is in the list already.")
    } else if files.len() >= MOST_FILES {
        Err("Remove a file first.")
    } else {
        files.push(file);
        Ok(())
    }
}

impl Card {
    pub fn show(&mut self, ui: &mut Ui) {
        if let Some(settings) = self.read.finished() {
            self.settings = Some(settings);
        }
        if let Some(false) = self.write.finished() {
            self.error = Some("The choice could not be saved.");
        }
        if self.settings.is_none() && !self.read.busy() {
            self.read.start(ui, events::settings);
        }
        let Some(before) = self.settings.clone() else {
            return;
        };
        let mut chosen = before.clone();
        if let Some(picked) = self.pick.finished() {
            self.error = match picked {
                Ok(Some(file)) => add(&mut chosen.files, file).err(),
                Ok(None) => None,
                Err(error) => Some(error),
            };
        }
        let hint = if cfg!(target_os = "linux") {
            "Events come from the calendars of this computer and its accounts, \
             and from calendar files that you choose."
        } else {
            "Events come from calendar files that you choose."
        };
        settings_card(ui, "Events in the calendar", Some(hint), |ui| {
            self.files(ui, &mut chosen);
            #[cfg(target_os = "linux")]
            crate::desktop::switch_row(ui, "Remind me ten minutes before", &mut chosen.remind);
            if let Some(error) = self.error {
                center::warning(ui, error);
            }
        });
        if chosen != before {
            self.settings = Some(chosen.clone());
            self.write.start(ui, move || {
                let saved = events::save(&chosen);
                #[cfg(target_os = "linux")]
                crate::timers::calendar_changed();
                saved.is_ok()
            });
        }
    }

    fn files(&mut self, ui: &mut Ui, chosen: &mut Settings) {
        let mut remove = None;
        for (at, file) in chosen.files.iter().enumerate() {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let folder = file.parent().unwrap_or(file).display().to_string();
            if center::row(ui, &name, &folder, |ui| {
                ui.add(Button::secondary(Icon::Close, "Remove")).clicked()
            }) {
                remove = Some(at);
            }
        }
        if let Some(at) = remove {
            chosen.files.remove(at);
            self.error = None;
        }
        #[cfg(target_os = "linux")]
        if ui
            .add_enabled(
                !self.pick.busy(),
                Button::secondary(Icon::Plus, "Add a calendar file"),
            )
            .clicked()
        {
            self.pick.start(ui, || {
                crate::control::pick_file("Choose a calendar", "Calendars", &["*.ics"])
                    .map_err(|_| "The window for choosing files could not be opened.")
            });
        }
        #[cfg(not(target_os = "linux"))]
        ui.horizontal(|ui| {
            wiz_ui::text_edit(ui, &mut self.typed)
                .hint_text("Path of a calendar file (.ics)")
                .desired_width(320.)
                .show(ui);
            if ui.add(Button::secondary(Icon::Plus, "Add")).clicked() {
                let file = PathBuf::from(self.typed.trim().trim_matches('"'));
                self.pick.start(ui, move || Ok(Some(file)));
                self.typed.clear();
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_added_once_and_only_if_it_is_there() {
        let folder = std::env::temp_dir().join(format!("shellwiz-card-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.ics");
        std::fs::write(&file, b"").unwrap();
        let mut files = Vec::new();
        assert!(add(&mut files, folder.join("none")).is_err());
        assert!(add(&mut files, file.clone()).is_ok());
        assert!(add(&mut files, file).is_err());
        assert_eq!(files.len(), 1);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
