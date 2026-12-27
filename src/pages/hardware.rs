//! What this computer is made of, and programs that stopped by themselves.
#[path = "hardware/bus.rs"]
pub mod bus;
#[path = "hardware/ids.rs"]
pub mod ids;
#[path = "../linux/pages/hardware.rs"]
pub mod native;
#[path = "hardware/presence.rs"]
pub mod presence;
#[path = "hardware/report.rs"]
pub mod report;

use crate::center::{self, Job};
use eframe::egui::Ui;
use report::Report;
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "hardware",
    title: "Hardware",
    words: "system information devices driver processor memory graphics drive network card sound display usb crash problem report copy",
    rows: &[],
    show: |ui, shown| shown.state::<Page>().show(ui),
};

#[derive(Default)]
pub struct Page {
    found: Option<Report>,
    read: Job<Report>,
    copied: bool,
}

impl Page {
    fn show(&mut self, ui: &mut Ui) {
        if let Some(found) = self.read.finished() {
            self.found = Some(found);
        }
        if self.found.is_none() && !self.read.busy() {
            self.read.start(ui, native::read);
        }
        let Some(found) = &self.found else {
            return center::waiting(ui, "Looking at the computer");
        };
        ui.horizontal(|ui| {
            if ui.add(Button::secondary(Icon::Copy, "Copy")).clicked() {
                ui.ctx().copy_text(report::text(found));
                self.copied = true;
            }
            let note = if self.copied {
                "Copied, without serial numbers or names."
            } else {
                "The copy has no serial numbers or names."
            };
            center::muted(ui, note);
        });
        settings_card(ui, "Parts", None, |ui| {
            let mut group = "";
            for item in &found.items {
                if item.group != group {
                    group = item.group;
                    ui.add_space(6.);
                    center::muted(ui, group);
                }
                center::row(ui, &item.name, &report::line(item), |_| {});
            }
        });
        if let Some(crashes) = &found.crashes {
            settings_card(
                ui,
                "Problems",
                Some("Programs that stopped by themselves"),
                |ui| {
                    if crashes.is_empty() {
                        center::muted(ui, "No program has stopped by itself.");
                    }
                    for crash in crashes {
                        center::row(ui, &crash.program, &crash.when, |_| {});
                    }
                },
            );
        }
    }
}
