//! Apps that draw their own title bar, and the setting each of them has for it.
#[path = "../linux/pages/own_bars.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::Ui;
use native::{Bar, Found};
use std::time::{Duration, Instant};
use wiz_ui::{Dropdown, settings::settings_card};

#[derive(Default)]
pub struct OwnBars {
    apps: Option<Vec<Found>>,
    read: Job<Vec<Found>>,
    change: Job<Result<(), String>>,
    error: Option<String>,
    /// The last time the card was drawn, to look again when the page opens.
    drawn: u64,
    /// When it looked last.
    looked: Option<Instant>,
}

/// How often it looks whether an app that is in the way was closed.
const AGAIN: Duration = Duration::from_secs(2);

const CHOICES: [(Option<Bar>, &str); 3] = [
    (Some(Bar::AppDecides), "The app decides"),
    (Some(Bar::Shared), "Same as other windows"),
    (Some(Bar::Own), "Its own"),
];

fn detail(app: &Found) -> String {
    match (app.running, app.close_first) {
        (true, true) => format!("Close {} to change this.", app.name),
        (true, false) => format!("Changes when {} starts the next time.", app.name),
        _ if app.bar.is_none() => "Its profiles have different settings.".into(),
        _ => String::new(),
    }
}

impl OwnBars {
    pub fn show(&mut self, ui: &mut Ui) {
        let pass = ui.ctx().cumulative_pass_nr();
        let opened = pass > self.drawn + 1;
        self.drawn = pass;
        if let Some(apps) = self.read.finished() {
            self.apps = Some(apps);
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.read.start(ui, native::read);
        }
        let waits = |app: &Found| app.running && app.close_first;
        let waits = self.apps.iter().flatten().any(waits);
        let again = waits && self.looked.is_none_or(|then| then.elapsed() >= AGAIN);
        if (opened || again || self.apps.is_none()) && !self.read.busy() {
            self.looked = Some(Instant::now());
            self.read.start(ui, native::read);
        }
        if waits {
            ui.ctx()
                .request_repaint_after(AGAIN + Duration::from_millis(50));
        }
        let Some(apps) = self.apps.clone().filter(|apps| !apps.is_empty()) else {
            return;
        };
        let mut change = None;
        settings_card(ui, "Apps with a title bar of their own", None, |ui| {
            center::muted(
                ui,
                "These apps can have the same title bar as other windows. This changes the setting that each app has for it.",
            );
            if let Some(error) = &self.error {
                center::warning(ui, error);
            }
            for app in &apps {
                center::row(ui, app.name, &detail(app), |ui| {
                    let mut bar = app.bar;
                    let free = !(app.running && app.close_first) && !self.change.busy();
                    ui.add_enabled_ui(free, |ui| {
                        let label = format!("Title bar of {}", app.name);
                        ui.add(Dropdown::new(&label, &mut bar, &CHOICES).width(200.));
                    });
                    if let Some(new) = bar.filter(|_| bar != app.bar) {
                        change = Some((app.name, new));
                    }
                });
            }
        });
        if let Some((name, bar)) = change {
            self.change.start(ui, move || native::apply(name, bar));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_has_to_be_closed_and_an_editor_does_not() {
        let mut app = Found {
            name: "Example",
            bar: None,
            running: true,
            close_first: true,
        };
        assert_eq!(detail(&app), "Close Example to change this.");
        app.close_first = false;
        assert_eq!(detail(&app), "Changes when Example starts the next time.");
        app.running = false;
        assert_eq!(detail(&app), "Its profiles have different settings.");
        app.bar = Some(Bar::Shared);
        assert_eq!(detail(&app), "");
    }
}
