//! What each app may use, with a switch for each.
#[path = "permissions/model.rs"]
mod model;
#[path = "../linux/pages/permissions.rs"]
mod native;

/// What the tray's sign for things in use asks as well.
pub(crate) mod shared {
    pub use super::model::{Kind, Use};
    pub use super::native::recording;
}

use super::Shown;
use crate::center::{self, Job};
use eframe::egui::Ui;
use model::{App, Kind, Use};
use std::time::{Duration, Instant};
use wiz_ui::settings::settings_card;

pub const PAGE: super::Page = super::Page {
    id: "permissions",
    title: "App permissions",
    words: "camera microphone location files notifications background screenshot privacy allow block",
    rows: &[],
    show,
};

const HONEST: &str = "Programs installed as ordinary packages can use the camera, microphone, location and files without asking. They cannot be limited here.";
/// Recording can begin at any time, so it is asked again after this.
const OLD: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
pub struct Found {
    /// Whether this computer keeps any list at all.
    lists: bool,
    apps: Vec<App>,
}

#[derive(Default)]
struct Page {
    found: Option<Found>,
    read: Job<Found>,
    uses: Option<Vec<Use>>,
    ask: Job<Option<Vec<Use>>>,
    asked: Option<Instant>,
    change: Job<Result<(), String>>,
    failed: Option<String>,
}

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    // The names that Start shows, by the file name of each app.
    let names: Vec<_> = shown
        .model
        .apps
        .iter()
        .filter_map(|app| {
            let id = app.path.file_stem()?.to_str()?;
            Some((id.to_owned(), app.label.clone()))
        })
        .collect();
    shown.state::<Page>().show(ui, &names);
}

fn label<'a>(names: &'a [(String, String)], id: &'a str) -> &'a str {
    let found = names.iter().find(|(other, _)| other == id);
    found.map_or(id, |(_, label)| label)
}

/// Whether the app records with what this switch gives.
fn in_use(uses: &[Use], app: &str, kind: Kind) -> bool {
    let kind = match kind {
        Kind::Devices => Kind::Camera,
        Kind::Sound => Kind::Microphone,
        kind => kind,
    };
    uses.iter().any(|used| used.app == app && used.kind == kind)
}

impl Page {
    fn update(&mut self, ui: &Ui) {
        if let Some(result) = self.change.finished() {
            self.failed = result.err();
            self.read.start(ui, native::read);
        }
        if let Some(found) = self.read.finished() {
            self.found = Some(found);
        }
        if self.found.is_none() && !self.read.busy() {
            self.read.start(ui, native::read);
        }
        if let Some(uses) = self.ask.finished() {
            self.uses = uses;
        }
        if !self.ask.busy() && self.asked.is_none_or(|at| at.elapsed() > OLD) {
            self.asked = Some(Instant::now());
            self.ask.start(ui, native::uses);
        }
    }

    fn show(&mut self, ui: &mut Ui, names: &[(String, String)]) {
        self.update(ui);
        center::muted(ui, HONEST);
        let Some(found) = &self.found else {
            return center::waiting(ui, "Looking at the apps");
        };
        if let Some(error) = &self.failed {
            center::warning(ui, error);
        }
        let uses = self.uses.as_deref().unwrap_or_default();
        if self.uses.is_some() {
            settings_card(ui, "Camera and microphone now", None, |ui| {
                if uses.is_empty() {
                    center::muted(ui, "No program is seen using them.");
                }
                for used in uses {
                    let app = if used.app.is_empty() {
                        &used.name
                    } else {
                        label(names, &used.app)
                    };
                    center::row(ui, app, used.kind.title(), |_| {});
                }
            });
        }
        if !found.lists {
            return center::muted(ui, "This computer keeps no list of app permissions.");
        }
        if found.apps.is_empty() {
            return center::muted(ui, "No app has asked for anything yet.");
        }
        let busy = self.change.busy() || self.read.busy();
        let mut turned = None;
        for app in &found.apps {
            ui.push_id(&app.id, |ui| {
                settings_card(ui, label(names, &app.id), None, |ui| {
                    if app.escapes {
                        center::muted(
                            ui,
                            "This app can start programs outside its limits, so these switches may not hold it.",
                        );
                    }
                    for permission in &app.permissions {
                        let kind = permission.kind;
                        let detail = if in_use(uses, &app.id, kind) {
                            "In use now"
                        } else {
                            &permission.detail
                        };
                        let mut on = permission.on;
                        ui.push_id(kind.title(), |ui| {
                            center::row(ui, kind.title(), detail, |ui| {
                                ui.add_enabled_ui(!busy, |ui| {
                                    center::switch(ui, &mut on, kind.title());
                                });
                            });
                        });
                        if on != permission.on {
                            turned = Some((app.id.clone(), kind, on));
                        }
                    }
                    if app.permissions.iter().any(|p| p.kind.table().is_none()) {
                        center::muted(ui, "A change to devices, sound or files counts when the app starts again.");
                    }
                });
            });
        }
        if let Some((app, kind, on)) = turned {
            self.failed = None;
            self.change
                .start(ui, move || native::change(&app, kind, on));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_called_what_start_calls_it() {
        let names = vec![("org.example.Chat".to_owned(), "Chat".to_owned())];
        assert_eq!(label(&names, "org.example.Chat"), "Chat");
        assert_eq!(label(&names, "org.example.Other"), "org.example.Other");
    }

    #[test]
    fn a_switch_says_when_it_is_in_use() {
        let uses = [Use {
            kind: Kind::Microphone,
            app: "a".into(),
            name: "A".into(),
        }];
        assert!(in_use(&uses, "a", Kind::Microphone) && in_use(&uses, "a", Kind::Sound));
        assert!(!in_use(&uses, "a", Kind::Camera) && !in_use(&uses, "b", Kind::Sound));
    }
}
