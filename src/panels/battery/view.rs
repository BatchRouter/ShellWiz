//! A bar for each battery, and the power mode.
use super::{Battery, Request, lock};
use eframe::egui::{Align, Label, Layout, RichText, Ui};
use wiz_ui::{Dropdown, Row, palette, progress};

impl Battery {
    pub fn show(&self, ui: &mut Ui) {
        let (read, busy, mode, notice) = {
            let shared = lock(&self.shared);
            (
                shared.read.clone(),
                shared.busy.clone(),
                shared.mode(),
                shared.notice.clone(),
            )
        };
        let muted = palette(ui.ctx()).muted;
        if read.devices.is_empty() {
            ui.label(RichText::new("No battery is connected.").color(muted));
        }
        for device in &read.devices {
            let line = if device.state.is_empty() {
                format!("{}%", device.percent)
            } else {
                format!("{}% · {}", device.percent, device.state)
            };
            Row::new(&device.name)
                .line(&line)
                .icon(device.icon)
                .show(ui);
            let part = f32::from(device.percent) / 100.0;
            progress(ui, &device.name, part);
            ui.add_space(8.0);
        }
        if !read.modes.is_empty() {
            ui.label(RichText::new("Power mode").strong());
            let options: Vec<(&str, &str)> = read.modes.iter().map(|&m| (m, m)).collect();
            let mut value = mode;
            let width = ui.available_width();
            ui.add(Dropdown::new("Power mode", &mut value, &options).width(width));
            if value != mode {
                lock(&self.shared).choose(value);
                self.send(Request::Mode(value));
                ui.ctx().request_repaint();
            }
        }
        if let Some(busy) = busy {
            ui.add_space(8.0);
            ui.label(RichText::new("Busiest right now").strong());
            let note = "Apps that keep the processor busy empty a battery faster.";
            ui.label(RichText::new(note).small().color(muted));
            if busy.is_empty() {
                ui.label(RichText::new("No app is busy.").color(muted));
            }
            for app in &busy {
                ui.horizontal(|ui| {
                    ui.add(Label::new(&app.name).truncate());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{}%", app.percent)).color(muted));
                    });
                });
            }
        }
        if let Some(notice) = notice {
            let color = ui.visuals().warn_fg_color;
            ui.label(RichText::new(notice).small().color(color));
        }
    }
}
