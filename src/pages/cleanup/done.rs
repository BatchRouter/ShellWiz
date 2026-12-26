//! "Cleaned up": one row for each time, to bring back or to free the space.
use super::{entry, files, list};
use crate::{
    center::{self, Job},
    cleanup::{self, Places, Row, Rows},
    desktop_icons::size_text,
};
use eframe::egui::Ui;
use std::{ffi::OsString, sync::Arc};
use wiz_ui::{Button, Icon, settings::settings_card};

enum Change {
    Back(OsString, Option<usize>),
    Free(OsString),
}

/// The rows, and how many lists could not be read.
type Shown = Result<(Vec<Arc<Row>>, usize), String>;

#[derive(Default)]
pub struct Done {
    read: Job<Result<Rows, String>>,
    rows: Option<Shown>,
    change: Job<(OsString, Result<String, String>)>,
    /// What the last change said, at the row it was made on.
    said: Option<(OsString, Result<String, String>)>,
    open: Option<OsString>,
    asking: Option<OsString>,
}

fn back_text(back: &cleanup::Back) -> String {
    let mut text = Vec::new();
    if back.back > 0 {
        text.push(format!("Brought back {}.", files(back.back)));
    }
    if back.taken > 0 {
        text.push(format!(
            "{} stayed here, because something new is at the old place.",
            files(back.taken)
        ));
    }
    if back.failed > 0 {
        text.push(format!("{} could not be brought back.", files(back.failed)));
    }
    text.join(" ")
}

impl Done {
    pub fn reload(&mut self) {
        self.rows = None;
    }

    fn start(&mut self, ui: &Ui, places: &Places, change: Change) {
        let places = places.clone();
        self.said = None;
        self.asking = None;
        self.change.start(ui, move || match change {
            Change::Back(folder, number) => {
                let back = cleanup::bring_back(&places, &folder, number);
                (folder, back.map(|back| back_text(&back)))
            }
            Change::Free(folder) => {
                let freed = cleanup::free(&places, &folder);
                (folder, freed.map(|()| "The space is free.".to_owned()))
            }
        });
    }

    pub fn show(&mut self, ui: &mut Ui, places: &Places) {
        if let Some(said) = self.change.finished() {
            self.said = Some(said);
            self.rows = None;
        }
        if let Some(rows) = self.read.finished() {
            self.rows = Some(rows.map(|rows| {
                let shown = rows.rows.into_iter().map(Arc::new).collect();
                (shown, rows.unreadable.len())
            }));
        }
        if self.rows.is_none() && !self.read.busy() {
            let places = places.clone();
            self.read.start(ui, move || cleanup::rows(&places));
        }
        let Some(rows) = &self.rows else {
            return;
        };
        let (rows, unreadable) = match rows {
            Ok((rows, unreadable)) => (rows.clone(), *unreadable),
            Err(message) => {
                ui.add_space(8.);
                center::warning(ui, message);
                return;
            }
        };
        if rows.is_empty() && unreadable == 0 && self.said.is_none() {
            return;
        }
        ui.add_space(8.);
        let mut change = None;
        settings_card(ui, "Cleaned up", None, |ui| {
            if !rows.is_empty() {
                center::muted(
                    ui,
                    "The space is free after 30 days, or at once with \"Free the space now\".",
                );
            }
            // A row can be gone after its last file came back.
            if let Some((folder, said)) = &self.said
                && !rows.iter().any(|row| &row.folder == folder)
            {
                say(ui, said);
            }
            if unreadable > 0 {
                center::warning(
                    ui,
                    "An earlier clean-up could not be read. Its files were left alone.",
                );
            }
            if self.change.busy() {
                center::waiting(ui, "One moment…");
            }
            for row in &rows {
                ui.add_enabled_ui(!self.change.busy(), |ui| {
                    change = self.row(ui, row).or(change.take());
                });
            }
        });
        if let Some(change) = change {
            self.start(ui, places, change);
        }
    }

    fn row(&mut self, ui: &mut Ui, row: &Row) -> Option<Change> {
        let mut change = None;
        let open = self.open.as_ref() == Some(&row.folder);
        let name = format!("Cleaned up {}", cleanup::day_text(row.made));
        let detail = format!(
            "{} · {} · Goes for good on {}.",
            files(row.files.len() as u64),
            size_text(row.bytes),
            cleanup::day_text(row.goes())
        );
        ui.push_id(&row.folder, |ui| {
            center::row(ui, &name, &detail, |_| {});
            let asking = self.asking.as_ref() == Some(&row.folder);
            center::question(ui, "free", asking, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if asking {
                        ui.label(format!(
                            "Delete {} for good? They cannot be brought back.",
                            files(row.files.len() as u64)
                        ));
                        let verb = format!("Delete {}", files(row.files.len() as u64));
                        if ui.add(Button::primary(Icon::Trash, &verb)).clicked() {
                            change = Some(Change::Free(row.folder.clone()));
                        }
                        if ui.add(Button::secondary(Icon::Back, "Keep them")).clicked() {
                            self.asking = None;
                        }
                        return;
                    }
                    if ui
                        .add(Button::secondary(Icon::Back, "Bring back"))
                        .clicked()
                    {
                        change = Some(Change::Back(row.folder.clone(), None));
                    }
                    let (icon, label) = if open {
                        (Icon::ChevronDown, "Hide files")
                    } else {
                        (Icon::ChevronRight, "Show files")
                    };
                    if ui.add(Button::quiet(icon, label)).clicked() {
                        self.open = (!open).then(|| row.folder.clone());
                    }
                    if ui
                        .add(Button::quiet(Icon::Trash, "Free the space now"))
                        .clicked()
                    {
                        self.asking = Some(row.folder.clone());
                    }
                });
            });
            if let Some((folder, said)) = &self.said
                && folder == &row.folder
            {
                say(ui, said);
            }
            if open {
                list(ui, "kept", row.files.len(), |ui, at| {
                    let file = &row.files[at];
                    entry(ui, &file.path, &size_text(file.size), |ui| {
                        if ui.small_button("Bring back").clicked() {
                            change = Some(Change::Back(row.folder.clone(), Some(file.number)));
                        }
                    });
                });
            }
        });
        change
    }
}

fn say(ui: &mut Ui, said: &Result<String, String>) {
    match said {
        Ok(text) => center::muted(ui, text),
        Err(text) => center::warning(ui, text),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::Back;

    #[test]
    fn a_taken_place_is_said() {
        let back = Back {
            back: 2,
            taken: 1,
            failed: 0,
        };
        assert_eq!(
            back_text(&back),
            "Brought back 2 files. 1 file stayed here, because something new is at the old place."
        );
    }
}
