//! Which notifications pop up, and how.
#[path = "../linux/pages/notifications.rs"]
mod native;

use crate::{
    center::{self, Job},
    desktop::switch_row,
};
use eframe::egui::{ComboBox, Ui};
use native::{Switch, Values};
use wiz_ui::{Button, Icon, radio_value, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "notifications",
    title: "Notifications",
    words: "quiet mode do not disturb pop-ups banners alerts messages sounds",
    rows: &[
        "Quiet mode",
        "Quiet from",
        "Quiet while an app fills the screen",
        "Show each one for",
        "Show a small bar for special keys",
    ],
    show: |ui, shown| {
        let twelve = shown.model.appearance.clock_12h;
        shown.state::<Notifications>().show(ui, twelve);
        if crate::session::own() && crate::wm::ours::get().is_some() {
            settings_card(ui, "Volume, brightness and other keys", None, |ui| {
                let on = &mut shown.model.appearance.key_bar;
                switch_row(ui, "Show a small bar for special keys", on);
            });
        }
        shown.options(ui);
    },
};

#[derive(Default)]
pub struct Notifications {
    values: Option<Values>,
    read: Job<Values>,
    change: Job<Result<(), String>>,
    test: Job<Result<(), String>>,
    error: Option<String>,
}

impl Notifications {
    pub fn show(&mut self, ui: &mut Ui, twelve: bool) {
        if let Some(values) = self.read.finished() {
            self.values = Some(values);
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.values = None;
        }
        if let Some(result) = self.test.finished() {
            self.error = result.err();
        }
        if self.values.is_none() && !self.read.busy() {
            self.read.start(ui, native::read);
        }
        if let Some(error) = &self.error {
            center::warning(ui, error);
        }
        if native::serving() {
            quiet_cards(ui, twelve);
        } else {
            settings_card(ui, "Pop-ups", None, |ui| self.desktop(ui));
        }
        settings_card(ui, "Try it", None, |ui| {
            if ui
                .add_enabled(
                    !self.test.busy(),
                    Button::secondary(Icon::Text, "Send a test notification"),
                )
                .clicked()
            {
                self.test.start(ui, native::send_test);
            }
        });
    }

    /// The choices of the desktop that shows the pop-ups itself.
    fn desktop(&mut self, ui: &mut Ui) {
        let Some(values) = &self.values else {
            center::waiting(ui, "Reading the settings");
            return;
        };
        if values.switches.is_empty() {
            center::muted(ui, "This desktop does not say how it shows notifications.");
            return;
        }
        let mut change = None;
        let popping = values
            .switches
            .iter()
            .all(|(switch, on)| *switch != Switch::Shown || *on);
        for &(switch, on) in &values.switches {
            ui.add_enabled_ui(popping || switch == Switch::Shown, |ui| {
                let mut value = on;
                switch_row(ui, switch.label(), &mut value);
                if value != on {
                    change = Some(native::Change::Switch(switch, value));
                }
            });
        }
        ui.add_enabled_ui(popping, |ui| {
            if let Some(seconds) = values.seconds {
                center::row(ui, "Show each one for", "", |ui| {
                    ComboBox::from_id_salt("notification-time")
                        .selected_text(length(seconds))
                        .show_ui(ui, |ui| {
                            for choice in [2, 4, 6, 8, 10, 15, 20, 30] {
                                if ui
                                    .selectable_label(choice == seconds, length(choice))
                                    .clicked()
                                    && choice != seconds
                                {
                                    change = Some(native::Change::Seconds(choice));
                                }
                            }
                        });
                });
            }
            if let Some(screen) = &values.screen {
                ui.label("With several displays, show them on");
                ui.horizontal_wrapped(|ui| {
                    for (id, label) in [
                        ("primary-screen", "The main display"),
                        ("active-screen", "The display in use"),
                    ] {
                        let mut chosen = screen.as_str();
                        if radio_value(ui, &mut chosen, id, label).clicked() && id != screen {
                            change = Some(native::Change::Screen(id));
                        }
                    }
                });
            }
        });
        if let Some(change) = change
            && !self.change.busy()
        {
            self.change.start(ui, move || native::apply(change));
        }
    }
}

/// The choices for the pop-ups that we show ourselves.
fn quiet_cards(ui: &mut Ui, twelve: bool) {
    if let Some(problem) = native::problem() {
        center::warning(ui, problem);
    }
    let now = native::quiet_choices();
    let mut new = now.clone();
    settings_card(ui, "Pop-ups", None, |ui| {
        switch_row(ui, "Quiet mode", &mut new.on);
        switch_row(ui, "Quiet at set times", &mut new.schedule);
        ui.add_enabled_ui(new.schedule, |ui| {
            // The last control added is the leftmost one.
            center::row(ui, "Quiet from", "", |ui| {
                time(ui, "quiet-to", &mut new.to, twelve);
                ui.label("to");
                time(ui, "quiet-from", &mut new.from, twelve);
            });
        });
        switch_row(
            ui,
            "Quiet while an app fills the screen",
            &mut new.fullscreen,
        );
        center::muted(
            ui,
            "Messages still arrive in the list by the clock. Urgent ones always pop up.",
        );
    });
    settings_card(ui, "Always show", None, |ui| {
        let apps = apps(&now);
        if apps.is_empty() {
            center::muted(ui, "Apps are listed here after they have sent something.");
        }
        for app in apps {
            let mut always = new.always.contains(&app);
            switch_row(ui, &app, &mut always);
            new.always_show(&app, always);
        }
    });
    let changed = (new.on, new.schedule, new.from, new.to, new.fullscreen)
        != (now.on, now.schedule, now.from, now.to, now.fullscreen);
    let apps_changed = apps(&now)
        .iter()
        .any(|app| new.always.contains(app) != now.always.contains(app));
    if changed || apps_changed {
        // Apps may have been added meanwhile, so only our own parts change.
        native::change_quiet(|quiet| {
            new.seen = std::mem::take(&mut quiet.seen);
            *quiet = new;
        });
    }
}

/// Every app that has sent something, by name.
fn apps(quiet: &native::Quiet) -> Vec<String> {
    let mut apps: Vec<String> = quiet.seen.iter().chain(&quiet.always).cloned().collect();
    apps.sort_by_key(|name| name.to_lowercase());
    apps.dedup();
    apps
}

fn time(ui: &mut Ui, id: &str, minute: &mut u16, twelve: bool) {
    ComboBox::from_id_salt(id)
        .selected_text(clock_text(*minute, twelve))
        .show_ui(ui, |ui| {
            for choice in (0..24 * 60).step_by(15) {
                ui.selectable_value(minute, choice, clock_text(choice, twelve));
            }
        });
}

fn clock_text(minute: u16, twelve: bool) -> String {
    let text = format!("{:02}:{:02}", minute / 60, minute % 60);
    if twelve {
        crate::clock::twelve_hour(&text)
    } else {
        text
    }
}

fn length(seconds: u32) -> String {
    format!("{seconds} seconds")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_are_listed_once_and_times_follow_the_clock() {
        let quiet = native::Quiet {
            seen: vec!["mail".into(), "Chat".into()],
            always: vec!["Chat".into()],
            ..Default::default()
        };
        assert_eq!(apps(&quiet), ["Chat", "mail"]);
        assert_eq!(clock_text(22 * 60, false), "22:00");
        assert_eq!(clock_text(22 * 60 + 15, true), "10:15 PM");
    }
}
