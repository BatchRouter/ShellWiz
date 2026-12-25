//! Snapshots of the system.
#[path = "../linux/pages/backup.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::{DragValue, Ui};
use native::{Program, Regular, Setup, Snapshot, State};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "backup",
    title: "Backup",
    words: "restore snapshot timeshift recovery copy go back",
    rows: &[],
    show: |ui, shown| shown.state::<Backup>().show(ui),
};

const READ_INTERVAL: Duration = Duration::from_secs(5);
const TICK: Duration = Duration::from_millis(500);

/// The question before going back, with what was ticked in it.
struct Restore {
    name: String,
    understood: bool,
    save_first: bool,
}

#[derive(Default)]
pub struct Backup {
    setup: Option<Setup>,
    read: Job<Setup>,
    last_read: Option<Instant>,
    comment: String,
    deleting: Option<String>,
    restoring: Option<Restore>,
    /// How often was changed here and not saved yet.
    schedule: Option<Vec<Regular>>,
    saving: bool,
    error: Option<String>,
}

impl Backup {
    pub fn show(&mut self, ui: &mut Ui) {
        if let Some(setup) = self.read.finished() {
            self.setup = Some(setup);
        }
        if !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            self.read.start(ui, native::setup);
        }
        let state = native::state();
        if self.saving && state.doing.is_none() {
            self.saving = false;
            if state.error.is_none()
                && let Some(Setup::Ready { schedule, .. }) = &mut self.setup
                && let Some(saved) = self.schedule.take()
            {
                *schedule = saved;
            }
        }
        ui.ctx().request_repaint_after(if state.doing.is_some() {
            TICK
        } else {
            READ_INTERVAL
        });

        if let Some(error) = &self.error {
            center::warning(ui, error);
        }
        match self.setup.clone() {
            None => center::waiting(ui, "Reading the backup settings"),
            Some(Setup::Missing) => center::muted(
                ui,
                "Install Timeshift to save snapshots of the system and go back to them.",
            ),
            Some(Setup::NotSetUp) => {
                settings_card(ui, "System snapshots", None, |ui| {
                    center::muted(
                        ui,
                        "Open Timeshift once to choose where snapshots are saved.",
                    );
                    self.open(ui, Program::Snapshots, "Open Timeshift");
                });
            }
            Some(setup) => {
                self.snapshots_card(ui, &state);
                self.schedule_card(ui, &setup, state.doing.is_some());
            }
        }
        if Program::Files.installed() {
            settings_card(ui, "Personal files", None, |ui| {
                center::muted(ui, "Snapshots keep the system, not your own files.");
                self.open(ui, Program::Files, "Back up your files");
            });
        }
    }

    fn open(&mut self, ui: &mut Ui, program: Program, label: &str) {
        if program.installed() && ui.add(Button::secondary(Icon::Open, label)).clicked() {
            self.error = program.open().err();
        }
    }

    fn snapshots_card(&mut self, ui: &mut Ui, state: &State) {
        settings_card(ui, "System snapshots", None, |ui| {
            if let Some(doing) = state.doing {
                center::waiting(ui, doing);
            } else if let Some(error) = &state.error {
                center::warning(ui, error);
            }
            ui.add_enabled_ui(state.doing.is_none(), |ui| {
                ui.horizontal(|ui| {
                    wiz_ui::text_edit(ui, &mut self.comment)
                        .hint_text("Note, such as before a big change")
                        .desired_width(300_f32.min(ui.available_width()))
                        .show(ui);
                    if ui
                        .add(Button::primary(Icon::Create, "Save a snapshot"))
                        .clicked()
                    {
                        native::create(&self.comment);
                        self.comment.clear();
                    }
                });
                let Some(snapshots) = &state.snapshots else {
                    if ui
                        .add(Button::secondary(Icon::View, "Show the snapshots"))
                        .clicked()
                    {
                        native::list();
                    }
                    center::muted(ui, "This needs your password.");
                    return;
                };
                if snapshots.is_empty() {
                    center::muted(ui, "There are no snapshots yet.");
                }
                for snapshot in snapshots {
                    let when = when(&snapshot.name);
                    let (delete, restore) = center::row(ui, &when, &snapshot.comment, |ui| {
                        let delete = ui.add(Button::secondary(Icon::Trash, "Delete"));
                        let restore = ui.add(Button::secondary(Icon::Back, "Restore"));
                        (delete.clicked(), restore.clicked())
                    });
                    if delete {
                        self.deleting = Some(snapshot.name.clone());
                        self.restoring = None;
                    }
                    if restore {
                        self.deleting = None;
                        self.restoring = Some(Restore {
                            name: snapshot.name.clone(),
                            understood: false,
                            save_first: true,
                        });
                    }
                    let asked = self.deleting.as_ref() == Some(&snapshot.name);
                    center::question(ui, ("delete", &snapshot.name), asked, |ui| {
                        if asked {
                            self.ask_delete(ui, snapshot, &when);
                        }
                    });
                    let asked = self
                        .restoring
                        .as_ref()
                        .is_some_and(|restore| restore.name == snapshot.name);
                    center::question(ui, ("restore", &snapshot.name), asked, |ui| {
                        if asked {
                            self.ask_restore(ui, &when);
                        }
                    });
                }
            });
        });
    }

    fn ask_restore(&mut self, ui: &mut Ui, when: &str) {
        let Some(restore) = &mut self.restoring else {
            return;
        };
        center::warning(
            ui,
            &format!(
                "Go back to {when}? The system files become as they were then. Apps and system settings from after that are lost. Your personal files stay as they are. The computer restarts by itself."
            ),
        );
        let save = "Save a snapshot of today first";
        center::row(ui, save, "So that you can come back to today", |ui| {
            center::switch(ui, &mut restore.save_first, save);
        });
        let understood = "I understand what is lost";
        center::row(ui, understood, "Save open work before you go on", |ui| {
            center::switch(ui, &mut restore.understood, understood);
        });
        let (go, cancel) = ui
            .horizontal(|ui| {
                let go = ui.add_enabled_ui(restore.understood, |ui| {
                    ui.add(Button::primary(Icon::Back, "Go back")).clicked()
                });
                let cancel = ui.add(Button::secondary(Icon::Close, "Cancel")).clicked();
                (go.inner, cancel)
            })
            .inner;
        if go {
            native::restore(&restore.name, restore.save_first);
        }
        if go || cancel {
            self.restoring = None;
        }
    }

    fn ask_delete(&mut self, ui: &mut Ui, snapshot: &Snapshot, when: &str) {
        center::warning(
            ui,
            &format!(
                "Delete the snapshot from {when}? You can no longer go back to how the system was then."
            ),
        );
        ui.horizontal(|ui| {
            if ui.add(Button::primary(Icon::Trash, "Delete it")).clicked() {
                self.deleting = None;
                native::delete(&snapshot.name);
            }
            if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                self.deleting = None;
            }
        });
    }

    fn schedule_card(&mut self, ui: &mut Ui, setup: &Setup, busy: bool) {
        let Setup::Ready { place, schedule } = setup else {
            return;
        };
        settings_card(ui, "Automatic snapshots", None, |ui| {
            let mut wanted = self.schedule.clone().unwrap_or_else(|| schedule.clone());
            ui.add_enabled_ui(!busy, |ui| {
                for one in &mut wanted {
                    let detail = if one.on { "Keeps the newest" } else { "" };
                    center::row(ui, one.often, detail, |ui| {
                        center::switch(ui, &mut one.on, one.often);
                        if one.on {
                            ui.add(DragValue::new(&mut one.keep).range(1..=99));
                        }
                    });
                }
            });
            self.schedule = (wanted != *schedule).then_some(wanted);
            let changed = self.schedule.is_some() && !busy;
            center::question(ui, "how often", changed, |ui| {
                if !changed {
                    return;
                }
                ui.horizontal(|ui| {
                    if ui.add(Button::primary(Icon::Check, "Save")).clicked()
                        && let Some(wanted) = &self.schedule
                    {
                        native::keep(wanted);
                        self.saving = true;
                    }
                    if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                        self.schedule = None;
                    }
                });
            });
            match place {
                Some(disk) => center::muted(ui, &format!("Saved on {disk}.")),
                None => center::warning(ui, "The disk for snapshots is not connected."),
            }
            self.open(ui, Program::Snapshots, "Choose another disk in Timeshift");
        });
    }
}

/// `2026-01-08_12-00-00` as `2026-01-08 at 12:00`.
fn when(name: &str) -> String {
    match name.split_once('_') {
        Some((date, time)) if time.len() >= 5 => {
            format!("{date} at {}", time[..5].replace('-', ":"))
        }
        _ => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_name_reads_as_a_date_and_time() {
        assert_eq!(when("2026-01-08_12-30-59"), "2026-01-08 at 12:30");
        assert_eq!(when("odd"), "odd");
    }
}
