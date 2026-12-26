//! How full each battery is, and where charging stops.
#[cfg_attr(target_os = "linux", path = "../linux/pages/batteries.rs")]
#[cfg_attr(windows, path = "../windows/pages/batteries.rs")]
mod native;

use crate::center::{self, Job};
use eframe::egui::{ComboBox, Label, ProgressBar, Ui};
use native::{Battery, Status};
use std::time::{Duration, Instant};
use wiz_ui::{palette, settings::settings_card};

const READ_INTERVAL: Duration = Duration::from_secs(10);

#[derive(Default)]
pub struct Batteries {
    status: Option<Status>,
    read: Job<Status>,
    last_read: Option<Instant>,
    change: Job<Result<(), String>>,
    error: Option<String>,
}

impl Batteries {
    /// Nothing at all on a computer without a battery.
    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let Some(status) = &self.status else {
            return;
        };
        if status.batteries.is_empty() {
            return;
        }
        let mut limit = status.limit;
        settings_card(ui, "Charge", None, |ui| {
            for battery in &status.batteries {
                center::row(ui, &battery.name, &detail(battery), |ui| {
                    ui.add_sized(
                        [48., wiz_ui::CONTROL_HEIGHT],
                        Label::new(format!("{:.0} %", battery.percent)),
                    );
                    let fill = if battery.percent < 15. {
                        ui.visuals().warn_fg_color
                    } else {
                        palette(ui.ctx()).accent
                    };
                    let bar = ProgressBar::new(battery.percent / 100.).fill(fill);
                    ui.add(bar.desired_width(144.).desired_height(7.));
                });
            }
            if let Some(limit) = &mut limit {
                let detail = "A battery that is always full wears out sooner.";
                center::row(ui, "Stop charging at", detail, |ui| {
                    ui.add_enabled_ui(!self.change.busy(), |ui| pick(ui, limit));
                });
            }
            if self.change.busy() {
                center::waiting(ui, "Changing the limit");
            } else if let Some(error) = &self.error {
                center::warning(ui, error);
            }
        });
        busiest(ui, &status.busy);
        if limit != status.limit
            && let Some(limit) = limit
        {
            self.error = None;
            self.change.start(ui, move || native::set_limit(limit));
        }
    }

    fn update(&mut self, ui: &Ui) {
        if let Some(status) = self.read.finished() {
            self.status = Some(status);
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.read = Job::default();
            self.last_read = None;
        }
        let due = |last: Instant| last.elapsed() >= READ_INTERVAL;
        if !self.read.busy() && self.last_read.is_none_or(due) {
            self.last_read = Some(Instant::now());
            self.read.start(ui, native::read);
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);
    }
}

fn busiest(ui: &mut Ui, apps: &[(String, u8)]) {
    if apps.is_empty() {
        return;
    }
    let note = "Apps that keep the processor busy empty a battery faster.";
    settings_card(ui, "Busiest right now", None, |ui| {
        center::muted(ui, note);
        for (name, percent) in apps {
            center::row(ui, name, "", |ui| ui.label(format!("{percent} %")));
        }
    });
}

fn pick(ui: &mut Ui, limit: &mut u8) {
    ComboBox::from_id_salt("charge limit")
        .width(208.)
        .selected_text(name(*limit))
        .show_ui(ui, |ui| {
            for &choice in native::LIMITS {
                ui.selectable_value(limit, choice, name(choice));
            }
        });
}

fn name(limit: u8) -> String {
    if limit == 100 {
        "Full".to_owned()
    } else {
        format!("{limit} %")
    }
}

fn detail(battery: &Battery) -> String {
    let health = battery
        .health
        .map(|health| format!("{health} % of its first capacity"));
    let cycles = battery.cycles.map(|cycles| format!("{cycles} charges"));
    [Some(battery.state.clone()), health, cycles]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("  ·  ")
}
