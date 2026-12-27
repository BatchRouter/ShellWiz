//! The color profiles of displays and printers.
#[path = "../linux/pages/color.rs"]
mod native;
#[path = "color/profile.rs"]
mod profile;

use crate::center::{self, Job};
use eframe::egui::{ComboBox, Ui};
use wiz_ui::{Button, Empty, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "color",
    title: "Color profiles",
    words: "colour icc icm calibration display printer screen",
    rows: &[],
    show: |ui, shown| shown.state::<Page>().show(ui),
};

pub fn present() -> bool {
    static FOUND: super::hardware::presence::Presence = super::hardware::presence::Presence::new();
    FOUND.get(native::present)
}

#[derive(Clone, Debug)]
pub struct Profile {
    pub path: String,
    pub title: String,
    pub colorspace: String,
    pub kind: String,
}

#[derive(Clone, Debug)]
pub struct Device {
    pub path: String,
    pub name: String,
    pub printer: bool,
    pub colorspace: String,
    /// The first one is in use.
    pub profiles: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Colors {
    pub devices: Vec<Device>,
    pub profiles: Vec<Profile>,
}

impl Colors {
    fn title(&self, path: &str) -> &str {
        let found = self.profiles.iter().find(|profile| profile.path == path);
        found.map_or("Unnamed profile", |profile| &profile.title)
    }

    /// Profiles that fit the device and are not on it yet.
    fn others<'a>(&'a self, device: &'a Device) -> impl Iterator<Item = &'a Profile> {
        let kind = if device.printer {
            "output-device"
        } else {
            "display-device"
        };
        self.profiles.iter().filter(move |profile| {
            profile.kind == kind
                && (device.colorspace.is_empty() || profile.colorspace == device.colorspace)
                && !device.profiles.contains(&profile.path)
        })
    }
}

pub enum Change {
    /// Puts a profile into use. The second is the device, the third the profile.
    Use(String, String),
    Remove(String, String),
    AddFile(Device),
}

#[derive(Default)]
pub struct Page {
    found: Option<Result<Colors, String>>,
    read: Job<Result<Colors, String>>,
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
        let colors = match &self.found {
            None => return center::waiting(ui, "Reading the color profiles"),
            Some(Err(error)) => return center::caution(ui, error),
            Some(Ok(colors)) => colors,
        };
        if let Some(error) = &self.failed {
            center::failed(ui, error);
        }
        if colors.devices.is_empty() {
            Empty::new(Icon::Display, "No display or printer has colors to set", "").show(ui);
        }
        let mut change = None;
        let busy = self.change.busy();
        for device in &colors.devices {
            ui.push_id(&device.path, |ui| {
                let kind = if device.printer { "Printer" } else { "Display" };
                settings_card(ui, &device.name, Some(kind), |ui| {
                    ui.add_enabled_ui(!busy, |ui| card(ui, colors, device, &mut change));
                });
            });
        }
        if let Some(change) = change {
            self.failed = None;
            self.change.start(ui, move || native::run(change));
        }
    }
}

fn card(ui: &mut Ui, colors: &Colors, device: &Device, change: &mut Option<Change>) {
    if device.profiles.is_empty() {
        center::muted(ui, "No profile is in use.");
    }
    for (index, profile) in device.profiles.iter().enumerate() {
        let detail = if index == 0 { "In use" } else { "" };
        ui.push_id(profile, |ui| {
            center::row(ui, colors.title(profile), detail, |ui| {
                if ui
                    .add(Button::secondary(Icon::Trash, "Take away"))
                    .clicked()
                {
                    *change = Some(Change::Remove(device.path.clone(), profile.clone()));
                }
                if index > 0 && ui.add(Button::secondary(Icon::Check, "Use")).clicked() {
                    *change = Some(Change::Use(device.path.clone(), profile.clone()));
                }
            });
        });
    }
    ui.horizontal_wrapped(|ui| {
        let others: Vec<_> = colors.others(device).collect();
        if !others.is_empty() {
            ComboBox::from_id_salt("other")
                .selected_text("Choose another profile")
                .width(260.)
                .show_ui(ui, |ui| {
                    for profile in others {
                        if ui.selectable_label(false, &profile.title).clicked() {
                            *change = Some(Change::Use(device.path.clone(), profile.path.clone()));
                        }
                    }
                });
        }
        if ui
            .add(Button::secondary(Icon::Folder, "Add a file"))
            .clicked()
        {
            *change = Some(Change::AddFile(device.clone()));
        }
    });
}
