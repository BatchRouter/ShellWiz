//! Screenshots of the preview, written to `evidence/`.
use crate::{App, Panel, log};
use eframe::egui::{self, Rect};
use std::time::{Duration, Instant};

const PANELS: [Panel; 9] = [
    Panel::Closed,
    Panel::Start,
    Panel::Quick,
    Panel::Calendar,
    Panel::Network,
    Panel::Mixer,
    Panel::TrayApps,
    Panel::Notifications,
    Panel::Settings,
];

pub struct Probe {
    step: usize,
    at: Instant,
    requested: bool,
}

impl Probe {
    pub fn new() -> Self {
        Self {
            step: 0,
            at: Instant::now(),
            requested: false,
        }
    }
    pub fn launched(&mut self, _child: std::process::Child) {}
}

impl App {
    /// Shows each panel, saves a picture of it and then closes.
    pub(super) fn probe(&mut self, ctx: &egui::Context, _bar: Rect, _popup: Rect) {
        if !self.model.loaded || self.check.at.elapsed() < Duration::from_millis(500) {
            return;
        }
        let Some(&panel) = PANELS.get(self.check.step) else {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        };
        if self.model.panel != panel {
            self.panel(panel);
            self.check.at = Instant::now();
            return;
        }
        if !self.check.requested {
            self.check.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            return;
        }
        let image = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = image {
            let name = format!("evidence/linux-{panel:?}.png").to_lowercase();
            if let Err(error) = shellwiz::save_screenshot(&name, &image) {
                log(&format!("Saving {name}: {error}"));
            }
            self.check = Probe {
                step: self.check.step + 1,
                at: Instant::now(),
                requested: false,
            };
        }
    }
}
