//! Thunderbolt devices and docks, and whether they may work.
#[path = "../linux/pages/docks.rs"]
mod native;
#[path = "docks/words.rs"]
mod words;

use crate::center::{self, Job};
use eframe::egui::Ui;
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "thunderbolt",
    title: "Thunderbolt & docks",
    words: "dock usb4 allow forget security port",
    rows: &[],
    show: |ui, shown| shown.state::<Page>().show(ui),
};

pub fn present() -> bool {
    static FOUND: super::hardware::presence::Presence = super::hardware::presence::Presence::new();
    FOUND.get(native::present)
}

#[derive(Clone, Debug, Default)]
pub struct Dock {
    pub path: String,
    pub uid: String,
    pub name: String,
    pub status: String,
    /// Remembered, with the answer it gets next time.
    pub stored: bool,
    pub policy: String,
}

#[derive(Clone, Debug, Default)]
pub struct Docks {
    pub level: String,
    pub devices: Vec<Dock>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Once,
    Always,
    Never,
}

#[derive(Default)]
pub struct Page {
    found: Option<Result<Docks, String>>,
    read: Job<Result<Docks, String>>,
    change: Job<Result<(), String>>,
    failed: Option<String>,
    counted: Option<u64>,
}

impl Page {
    fn update(&mut self, ui: &Ui) {
        native::watch();
        if let Some(result) = self.change.finished() {
            self.failed = result.err();
            self.read = Job::default();
            self.counted = None;
        }
        if let Some(found) = self.read.finished() {
            self.found = Some(found);
        }
        let changes = native::changes();
        if !self.read.busy() && self.counted != Some(changes) {
            self.counted = Some(changes);
            self.read.start(ui, native::read);
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let docks = match &self.found {
            None => return center::waiting(ui, "Looking for devices"),
            Some(Err(error)) => return center::caution(ui, error),
            Some(Ok(docks)) => docks,
        };
        if let Some(sentence) = words::level(&docks.level) {
            center::muted(ui, sentence);
        }
        if let Some(error) = &self.failed {
            center::failed(ui, error);
        }
        let mut pressed = None;
        let busy = self.change.busy();
        settings_card(ui, "Devices", None, |ui| {
            if docks.devices.is_empty() {
                center::muted(ui, "No device is connected or remembered.");
            }
            for dock in &docks.devices {
                ui.push_id(&dock.uid, |ui| {
                    center::row(ui, &dock.name, words::state(dock), |ui| {
                        ui.add_enabled_ui(!busy, |ui| {
                            for (answer, icon, label) in [
                                (Answer::Never, Icon::Trash, "Forget"),
                                (Answer::Always, Icon::Check, "Always allow"),
                                (Answer::Once, Icon::Play, "Allow once"),
                            ] {
                                if words::can(dock, answer)
                                    && ui.add(Button::secondary(icon, label)).clicked()
                                {
                                    pressed = Some((dock.clone(), answer));
                                }
                            }
                        });
                    });
                });
            }
        });
        if let Some((dock, answer)) = pressed {
            self.failed = None;
            self.change.start(ui, move || native::answer(&dock, answer));
        }
    }
}
