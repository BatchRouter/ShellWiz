//! Fields shared by the forms, adding a network and sharing one.
use eframe::egui::{self, Id, Ui, vec2};
use wiz_ui::{Button, Icon, radio_value, settings::settings_card};

use super::details::Details;
use super::native::profile::{Auth, Field, PASSWORD_RULE, Problems, usable_password, wipe};
use super::native::{self, Snapshot};
use super::{Connections, Done, Place, reveal};
use crate::center;

const LABEL_WIDTH: f32 = 150.;
/// The password boxes, so what was typed can be dropped from the text memory.
const SECRETS: [&str; 4] = ["password", "key-password", "hidden", "hotspot"];

fn secret_id(name: &str) -> Id {
    Id::new(("connections-secret", name))
}

/// The text field keeps an undo history, which holds the password.
pub fn forget_typed(ctx: &egui::Context) {
    ctx.data_mut(|data| {
        for name in SECRETS {
            data.remove::<egui::text_edit::TextEditState>(secret_id(name));
        }
    });
}

pub fn password(ui: &mut Ui, name: &str, text: &mut String, hint: &str) {
    // Reserve once, so typing leaves no copies behind in freed memory.
    if text.capacity() < 256 {
        text.reserve(256);
    }
    let width = ui.available_width().min(320.);
    wiz_ui::text_edit(ui, text)
        .id(secret_id(name))
        .password(true)
        .char_limit(128)
        .hint_text(hint)
        .desired_width(width)
        .show(ui);
}

pub fn text(ui: &mut Ui, value: &mut String, hint: &str) {
    let width = ui.available_width().min(320.);
    wiz_ui::text_edit(ui, value)
        .hint_text(hint)
        .desired_width(width)
        .show(ui);
}

/// A labelled control, with what is wrong with it right below.
pub fn field(
    ui: &mut Ui,
    problems: &Problems,
    id: Option<Field>,
    label: &str,
    add: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(LABEL_WIDTH, wiz_ui::CONTROL_HEIGHT),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.set_min_width(LABEL_WIDTH);
                ui.label(label);
            },
        );
        ui.vertical(|ui| {
            add(ui);
            for (_, problem) in problems.iter().filter(|p| Some(p.0) == id) {
                center::warning(ui, problem);
            }
        });
    });
}

/// A list of choices, each with the value it stands for.
pub fn choice<T: PartialEq + Clone>(ui: &mut Ui, id: &str, value: &mut T, choices: &[(T, &str)]) {
    let shown = choices
        .iter()
        .find(|c| c.0 == *value)
        .map_or("As it is", |c| c.1);
    egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .width(200.)
        .show_ui(ui, |ui| {
            for (choice, label) in choices {
                ui.selectable_value(value, choice.clone(), *label);
            }
        });
}

pub struct Hidden {
    name: String,
    auth: Auth,
    password: String,
    problems: Problems,
    fresh: bool,
}

impl Default for Hidden {
    fn default() -> Self {
        Self {
            name: String::new(),
            auth: Auth::Wpa2,
            password: String::new(),
            problems: Problems::new(),
            fresh: true,
        }
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        wipe(&mut self.password);
    }
}

#[derive(Default)]
pub struct Spot {
    /// `None` until something is typed, so the saved name shows.
    name: Option<String>,
    password: String,
    problems: Problems,
}

impl Spot {
    pub fn password_sent(&mut self) {
        wipe(&mut self.password);
        self.name = None;
    }
}

impl Drop for Spot {
    fn drop(&mut self) {
        wipe(&mut self.password);
    }
}

fn check_name(name: &str, problems: &mut Problems) {
    if name.is_empty() || name.len() > 32 {
        problems.push((Field::Name, "Use a name of 1 to 32 characters.".into()));
    }
}

fn check_hidden(form: &Hidden) -> Problems {
    let mut problems = Problems::new();
    check_name(&form.name, &mut problems);
    if matches!(form.auth, Auth::Wpa2 | Auth::Wpa3)
        && !usable_password(&form.password, form.auth == Auth::Wpa3)
    {
        let rule = if form.password.is_empty() {
            "Type the password."
        } else {
            PASSWORD_RULE
        };
        problems.push((Field::Password, rule.into()));
    }
    problems
}

/// `saved` is whether a password is already kept.
fn check_spot(name: &str, password: &str, saved: bool) -> Problems {
    let mut problems = Problems::new();
    check_name(name, &mut problems);
    if !(saved && password.is_empty()) && !(8..=63).contains(&password.len()) {
        problems.push((Field::Password, PASSWORD_RULE.into()));
    }
    problems
}

impl Connections {
    pub(super) fn add_buttons(&mut self, ui: &mut Ui, data: &Snapshot) {
        if let Some(mut form) = self.hidden.take() {
            if self.hidden_form(ui, data, &mut form) {
                self.hidden = Some(form);
            } else {
                forget_typed(ui.ctx());
            }
        } else if let Some(mut name) = self.wired.take() {
            if self.wired_form(ui, &mut name) {
                self.wired = Some(name);
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                if data.card.is_some()
                    && ui
                        .add(Button::secondary(
                            Icon::Network,
                            "Connect to a hidden network",
                        ))
                        .clicked()
                {
                    self.hidden = Some(Hidden::default());
                }
                if ui
                    .add(Button::secondary(Icon::Plus, "Add a wired network"))
                    .clicked()
                {
                    self.wired = Some("Wired connection".into());
                }
            });
        }
        self.status(ui, Place::Add);
    }

    /// Returns whether the form stays open.
    fn hidden_form(&mut self, ui: &mut Ui, data: &Snapshot, form: &mut Hidden) -> bool {
        ui.separator();
        reveal(ui, &mut form.fresh);
        super::heading(ui, "Connect to a hidden network");
        let problems = form.problems.clone();
        field(ui, &problems, Some(Field::Name), "Network name", |ui| {
            text(ui, &mut form.name, "Exactly as it was set up");
        });
        field(ui, &problems, None, "Security", |ui| {
            ui.horizontal_wrapped(|ui| {
                radio_value(ui, &mut form.auth, Auth::Open, "None");
                radio_value(ui, &mut form.auth, Auth::Wpa2, "WPA2 personal");
                radio_value(ui, &mut form.auth, Auth::Wpa3, "WPA3 personal");
                radio_value(ui, &mut form.auth, Auth::Company, "Company");
            });
        });
        let company = form.auth == Auth::Company;
        if matches!(form.auth, Auth::Wpa2 | Auth::Wpa3) {
            field(ui, &problems, Some(Field::Password), "Password", |ui| {
                password(ui, "hidden", &mut form.password, "");
            });
        }
        let mut open = true;
        ui.horizontal(|ui| {
            let label = if company { "Continue" } else { "Connect" };
            if ui.add(Button::primary(Icon::Link, label)).clicked() {
                form.problems = check_hidden(form);
                if company && form.problems.is_empty() {
                    // The same form as for a company network in the list.
                    self.details = Some(Details::join(form.name.as_bytes(), true));
                    open = false;
                } else if form.problems.is_empty()
                    && let Some(card) = &data.card
                {
                    let device = card.device.clone();
                    let settings = native::profile::hidden(&form.name, form.auth, &form.password);
                    self.run(ui, Place::Add, move || {
                        let nm = native::changing()?;
                        let profile = nm.add(&settings)?;
                        nm.activate(&profile, &device)
                            .map(|()| Done::Joined)
                            .map_err(|error| {
                                // A network that never worked is not remembered.
                                match nm.forget(&profile) {
                                    Ok(()) => error,
                                    Err(_) => format!("{error} It stays in the list."),
                                }
                            })
                    });
                }
            }
            if ui.add(Button::quiet(Icon::Back, "Cancel")).clicked() {
                self.error = None;
                open = false;
            }
        });
        open
    }

    fn wired_form(&mut self, ui: &mut Ui, name: &mut String) -> bool {
        ui.separator();
        super::heading(ui, "Add a wired network");
        field(ui, &Problems::new(), None, "Name", |ui| text(ui, name, ""));
        let mut open = true;
        ui.horizontal(|ui| {
            let named = !name.trim().is_empty();
            if ui
                .add_enabled(named, Button::primary(Icon::Plus, "Add"))
                .clicked()
            {
                let settings = native::profile::wired(name.trim());
                self.run(ui, Place::Add, move || {
                    native::changing()?.add(&settings).map(Done::Added)
                });
            }
            open = !ui.add(Button::quiet(Icon::Back, "Cancel")).clicked();
            if !open {
                self.error = None;
            }
        });
        open
    }

    pub(super) fn hotspot_card(&mut self, ui: &mut Ui, data: &Snapshot) {
        let Some(card) = &data.card else { return };
        settings_card(ui, "Share this connection as a Wi-Fi hotspot", None, |ui| {
            if !card.can_share {
                return center::muted(ui, "This Wi-Fi adapter cannot share a connection.");
            }
            self.status(ui, Place::Hotspot);
            let existing = data.hotspot.clone();
            let link = existing.as_ref().and_then(|spot| spot.link.clone());
            let mut name = self.spot.name.clone().unwrap_or_else(|| {
                existing
                    .as_ref()
                    .map_or_else(|| "Hotspot".into(), |spot| spot.name.clone())
            });
            let problems = self.spot.problems.clone();
            let wifi_off = data.wifi.as_ref().is_some_and(|wifi| !wifi.on);
            ui.add_enabled_ui(!self.change.busy(), |ui| {
                ui.add_enabled_ui(link.is_none(), |ui| {
                    field(ui, &problems, Some(Field::Name), "Name", |ui| {
                        let before = name.clone();
                        text(ui, &mut name, "");
                        if name != before {
                            self.spot.name = Some(name.clone());
                        }
                    });
                    field(ui, &problems, Some(Field::Password), "Password", |ui| {
                        let hint = if existing.is_some() {
                            "Leave empty to keep the saved one"
                        } else {
                            "8 to 63 characters, WPA2"
                        };
                        password(ui, "hotspot", &mut self.spot.password, hint);
                    });
                });
                if wifi_off {
                    center::muted(ui, "Turn Wi-Fi on first.");
                } else if link.is_some() {
                    center::muted(ui, "Turn it off to change the name or password.");
                } else if let Some(network) = &card.connected {
                    center::muted(
                        ui,
                        &format!("Turning it on disconnects Wi-Fi from {network}."),
                    );
                }
                let mut on = link.is_some();
                ui.add_enabled_ui(!wifi_off, |ui| {
                    crate::desktop::switch_row(ui, "Hotspot", &mut on);
                });
                if on == link.is_some() {
                    return;
                }
                if let Some(link) = &link {
                    let active = link.active.clone();
                    self.run(ui, Place::Hotspot, move || {
                        native::changing()?
                            .deactivate(&active)
                            .map(|()| Done::Nothing)
                    });
                    return;
                }
                self.spot.problems = check_spot(&name, &self.spot.password, existing.is_some());
                if self.spot.problems.is_empty() {
                    let device = card.device.clone();
                    let path = existing.as_ref().map(|spot| spot.path.clone());
                    let mut secret = self.spot.password.clone();
                    self.run(ui, Place::Hotspot, move || {
                        let done = native::changing()
                            .and_then(|nm| nm.share(path.as_deref(), &device, &name, &secret));
                        wipe(&mut secret);
                        done.map(|()| Done::Joined)
                    });
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_networks_and_hotspots_need_a_name_and_a_good_password() {
        let mut form = Hidden::default();
        form.name = "Example".into();
        assert_eq!(check_hidden(&form)[0].0, Field::Password);
        form.auth = Auth::Open;
        assert!(check_hidden(&form).is_empty());
        form.name = "x".repeat(33);
        assert_eq!(check_hidden(&form)[0].0, Field::Name);
        assert!(check_spot("Spot", "", true).is_empty());
        assert!(check_spot("Spot", "12345678", false).is_empty());
        for wrong in ["", "1234567", &"a".repeat(64)] {
            assert_eq!(check_spot("Spot", wrong, false).len(), 1, "{wrong}");
        }
    }
}
