//! Drawing tablets, through the settings the desktop already has for them.
#[path = "tablet/area.rs"]
mod area;
#[path = "tablet/devices.rs"]
mod devices;
#[path = "../linux/pages/tablet.rs"]
mod native;
#[path = "tablet/view.rs"]
mod view;

use crate::center::{self, Job};
use devices::Tablet;
use eframe::egui::Ui;
use wiz_ui::{Empty, Icon};

pub const PAGE: super::Page = super::Page {
    id: "tablet",
    title: "Drawing tablet",
    words: "pen stylus wacom pressure buttons left handed area draw",
    rows: &[],
    show: |ui, shown| shown.state::<Page>().show(ui),
};

pub fn present() -> bool {
    static FOUND: super::hardware::presence::Presence = super::hardware::presence::Presence::new();
    FOUND.get(|| !native::tablets().is_empty())
}

/// The settings of one tablet. An empty text means the desktop lacks the key.
#[derive(Clone, Debug)]
pub struct Settings {
    pub tablet: Tablet,
    pub area: [f64; 4],
    pub left_handed: bool,
    pub keep_shape: bool,
    pub output: [String; 3],
    /// The two buttons on the pen.
    pub pen: [String; 2],
    pub pressure: String,
    /// What each button on the tablet does, and the keys it types.
    pub pads: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    pub tablets: Vec<Settings>,
    /// Name and id of each display.
    pub screens: Vec<(String, [String; 3])>,
}

pub enum Change {
    Area([f64; 4]),
    LeftHanded(bool),
    KeepShape(bool),
    Output([String; 3]),
    Pen(usize, &'static str),
    Pressure(usize),
    Pad(usize, &'static str, &'static str),
}

#[derive(Default)]
pub struct Page {
    found: Option<Result<Found, String>>,
    read: Job<Result<Found, String>>,
    change: Job<Result<(), String>>,
    failed: Option<String>,
}

impl Page {
    fn show(&mut self, ui: &mut Ui) {
        if let Some(result) = self.change.finished() {
            self.failed = result.err();
            if self.failed.is_some() {
                self.found = None;
            }
        }
        if let Some(found) = self.read.finished() {
            self.found = Some(found);
        }
        if self.found.is_none() && !self.read.busy() {
            self.read.start(ui, native::read);
        }
        let found = match &mut self.found {
            None => return center::waiting(ui, "Looking for the tablet"),
            Some(Err(error)) => return center::caution(ui, error),
            Some(Ok(found)) => found,
        };
        if let Some(error) = &self.failed {
            center::failed(ui, error);
        }
        if found.tablets.is_empty() {
            Empty::new(Icon::Edit, "No drawing tablet is connected", "").show(ui);
        }
        let mut changed = None;
        for settings in &mut found.tablets {
            ui.push_id(settings.tablet.id.clone(), |ui| {
                if let Some(change) = view::show(ui, settings, &found.screens) {
                    changed = Some((settings.tablet.id.clone(), change));
                }
            });
        }
        // One change at a time, so a later one cannot be overtaken.
        if let Some((id, change)) = changed {
            self.failed = None;
            self.change.start(ui, move || native::run(&id, change));
        }
    }
}
