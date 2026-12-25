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
    words: "do not disturb pop-ups banners alerts messages sounds",
    rows: &["Do not disturb", "Show each one for"],
    show: |ui, shown| {
        shown.state::<Notifications>().show(ui);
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
    pub fn show(&mut self, ui: &mut Ui) {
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
        settings_card(ui, "Pop-ups", None, |ui| {
            if native::serving() {
                let mut quiet = native::do_not_disturb();
                switch_row(ui, "Do not disturb", &mut quiet);
                if quiet != native::do_not_disturb()
                    && let Err(error) = native::set_do_not_disturb(quiet)
                {
                    self.error = Some(error);
                }
                center::muted(
                    ui,
                    "Messages still arrive in the list by the clock. Urgent ones always pop up.",
                );
            } else {
                self.desktop(ui);
            }
        });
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

fn length(seconds: u32) -> String {
    format!("{seconds} seconds")
}
