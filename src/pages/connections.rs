//! Saved networks, their details and sharing.
#[path = "../linux/pages/connections.rs"]
mod native;

mod details;
mod forms;

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Align, Ui};
use wiz_ui::{Button, Icon, settings::settings_card};

use crate::center::{self, Job};
use native::profile::Kind;
use native::{Link, Saved, Snapshot};

const READ_INTERVAL: Duration = Duration::from_secs(5);

/// The card a message belongs to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Switches,
    List,
    /// Below the question about forgetting.
    Forget,
    /// Below the forms for a new network.
    Add,
    Details,
    Hotspot,
}

/// What a finished change leads to.
enum Done {
    Nothing,
    Forgot,
    Saved {
        profile: String,
        link: Option<Link>,
        /// What "Use now" can go back to.
        before: Option<native::Addresses>,
    },
    Added(String),
    Joined,
    /// A company sign-in that did not work, and the profile left behind.
    SignInFailed(String, Option<String>),
}

#[derive(Default)]
pub struct Connections {
    data: Option<Result<Snapshot, String>>,
    read: Job<Result<Snapshot, String>>,
    last_read: Option<Instant>,
    change: Job<Result<Done, String>>,
    working_in: Option<Place>,
    error: Option<(Place, String)>,
    note: Option<String>,
    /// The profile and link to reconnect after saving one in use.
    use_now: Option<(String, Link, Option<native::Addresses>)>,
    /// The profile being asked about.
    forget: Option<String>,
    details: Option<details::Details>,
    hidden: Option<forms::Hidden>,
    wired: Option<String>,
    spot: forms::Spot,
    radios_changed: bool,
}

impl Connections {
    /// True once after the radios or the connection changed, so the list of
    /// nearby networks can be read again.
    pub fn take_radios_changed(&mut self) -> bool {
        std::mem::take(&mut self.radios_changed)
    }

    /// Opens the sign-in form for a company network. Nothing is saved yet.
    pub fn join_company(&mut self, ui: &Ui, ssid: Vec<u8>) {
        if self.change.busy() {
            return;
        }
        forms::forget_typed(ui.ctx());
        self.error = None;
        self.note = None;
        self.forget = None;
        self.details = Some(details::Details::join(&ssid, false));
        ui.ctx().request_repaint();
    }

    /// The radios, above the list of nearby networks.
    pub fn switches(&mut self, ui: &mut Ui) {
        self.receive(ui);
        let data = match &self.data {
            Some(Ok(data)) => data,
            Some(Err(error)) => return center::caution(ui, error),
            None => return center::waiting(ui, "Reading the network"),
        };
        let (wifi, airplane) = (data.wifi.clone(), data.airplane.clone());
        settings_card(ui, "Wireless", None, |ui| {
            self.status(ui, Place::Switches);
            ui.add_enabled_ui(!self.change.busy(), |ui| {
                if let Some(wifi) = wifi {
                    let detail = if wifi.locked {
                        "Held off by a switch or key on this computer"
                    } else {
                        ""
                    };
                    let mut on = wifi.on;
                    center::row(ui, "Wi-Fi", detail, |ui| {
                        ui.add_enabled_ui(!wifi.locked, |ui| center::switch(ui, &mut on, "Wi-Fi"));
                    });
                    if on != wifi.on {
                        self.run(ui, Place::Switches, move || {
                            native::switch_wifi(on).map(|()| Done::Nothing)
                        });
                    }
                }
                let detail = if airplane.radio.locked {
                    "Held on by a switch or key on this computer"
                } else if airplane.all {
                    "Turns off all radios"
                } else {
                    "Turns off Wi-Fi and mobile broadband. Bluetooth stays on."
                };
                let mut on = airplane.radio.on;
                center::row(ui, "Airplane mode", detail, |ui| {
                    ui.add_enabled_ui(!airplane.radio.locked, |ui| {
                        center::switch(ui, &mut on, "Airplane mode")
                    });
                });
                if on != airplane.radio.on {
                    self.run(ui, Place::Switches, move || {
                        native::switch_airplane(on).map(|()| Done::Nothing)
                    });
                }
            });
        });
    }

    /// Everything below the list of nearby networks.
    pub fn show(&mut self, ui: &mut Ui) {
        self.receive(ui);
        let Some(Ok(data)) = &self.data else { return };
        let data = data.clone();
        ui.add_space(8.);
        if self.details.is_some() {
            self.details_card(ui, &data);
        } else {
            self.saved_card(ui, &data);
        }
        self.hotspot_card(ui, &data);
        if data.editor
            && ui
                .add(Button::quiet(Icon::Open, "Other connection types"))
                .clicked()
            && let Err(error) = native::open_editor()
        {
            self.error = Some((Place::List, error));
        }
    }

    fn receive(&mut self, ui: &mut Ui) {
        if let Some(data) = self.read.finished() {
            self.data = Some(data);
        }
        if let Some(result) = self.change.finished() {
            let place = self.working_in.take().unwrap_or(Place::List);
            // The state shown is the one read back after the change.
            self.last_read = None;
            self.radios_changed |= place == Place::Switches;
            match result {
                Ok(done) => self.done(ui, done),
                Err(error) => self.error = Some((place, error)),
            }
        }
        if let Some(details) = &mut self.details {
            details.receive();
        }
        if !self.read.busy()
            && !self.change.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            self.read.start(ui, native::read);
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);
    }

    fn run(
        &mut self,
        ui: &Ui,
        place: Place,
        work: impl FnOnce() -> Result<Done, String> + Send + 'static,
    ) {
        self.error = None;
        self.note = None;
        self.use_now = None;
        self.working_in = Some(place);
        self.change.start(ui, work);
    }

    /// Progress, problems and results of the card at `place`.
    fn status(&mut self, ui: &mut Ui, place: Place) {
        if self.working_in == Some(place) && self.change.busy() {
            center::waiting(ui, "Waiting for the system. It may ask for your password.");
        } else if let Some((at, error)) = &self.error
            && *at == place
        {
            center::failed(ui, error);
        }
    }

    fn done(&mut self, ui: &Ui, done: Done) {
        match done {
            Done::Nothing => {}
            Done::Forgot => {
                self.forget = None;
                self.note = Some("Forgotten.".into());
            }
            Done::Saved {
                profile,
                link,
                before,
            } => {
                self.close_details(ui);
                self.note = Some("Saved.".into());
                self.use_now = link.map(|link| (profile, link, before));
            }
            Done::Added(profile) => {
                self.wired = None;
                self.details = Some(details::Details::open(ui, profile, None));
            }
            Done::SignInFailed(error, left) => {
                self.error = Some((Place::Details, error));
                if let Some(details) = &mut self.details {
                    details.left(left);
                }
            }
            Done::Joined => {
                self.radios_changed = true;
                if self.details.as_ref().is_some_and(|d| d.is_draft()) {
                    self.details = None;
                }
                forms::forget_typed(ui.ctx());
                self.hidden = None;
                self.spot.password_sent();
                self.note = Some("Connected.".into());
            }
        }
    }

    fn close_details(&mut self, ui: &Ui) {
        forms::forget_typed(ui.ctx());
        self.details = None;
    }

    fn saved_card(&mut self, ui: &mut Ui, data: &Snapshot) {
        settings_card(ui, "Saved networks", None, |ui| {
            self.status(ui, Place::List);
            if let Some(note) = self.note.clone() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(note);
                    if self.use_now.is_some()
                        && ui
                            .add(Button::secondary(Icon::Refresh, "Use now"))
                            .on_hover_text("Reconnects with the new settings")
                            .clicked()
                        && let Some((profile, link, before)) = self.use_now.take()
                    {
                        self.run(ui, Place::List, move || {
                            native::use_now(&profile, &link.device, before).map(|()| Done::Joined)
                        });
                    }
                });
            }
            ui.add_enabled_ui(!self.change.busy(), |ui| {
                if data.saved.is_empty() {
                    center::muted(ui, "No networks are saved yet.");
                }
                for saved in &data.saved {
                    ui.push_id(&saved.path, |ui| self.saved_row(ui, saved));
                }
                ui.add_space(6.);
                self.add_buttons(ui, data);
            });
        });
    }

    fn saved_row(&mut self, ui: &mut Ui, saved: &Saved) {
        let state = if saved.link.is_some() {
            "Connected".into()
        } else {
            last_used(saved.used, now())
        };
        let detail = format!("{} · {state}", saved.kind.label());
        center::row(ui, &saved.name, &detail, |ui| {
            if ui.add(Button::quiet(Icon::Trash, "Forget")).clicked() {
                self.forget = Some(saved.path.clone());
            }
            if ui.add(Button::secondary(Icon::Edit, "Details")).clicked() {
                self.forget = None;
                self.note = None;
                self.error = None;
                self.details = Some(details::Details::open(
                    ui,
                    saved.path.clone(),
                    saved.link.clone(),
                ));
            }
        });
        let asked = self.forget.as_ref() == Some(&saved.path);
        center::question(ui, ("forget", &saved.path), asked, |ui| {
            if asked {
                self.ask_forget(ui, saved);
            }
        });
    }

    fn ask_forget(&mut self, ui: &mut Ui, saved: &Saved) {
        let lost = match saved.kind {
            Kind::Wired => "Its settings and any saved password are removed.",
            Kind::Wifi | Kind::Hotspot => "Its saved password and settings are removed.",
        };
        center::warning(ui, &format!("Forget {}? {lost}", saved.name));
        self.status(ui, Place::Forget);
        ui.horizontal(|ui| {
            if ui.add(Button::primary(Icon::Trash, "Forget it")).clicked() {
                let profile = saved.path.clone();
                self.run(ui, Place::Forget, move || {
                    native::changing()?.forget(&profile).map(|()| Done::Forgot)
                });
            }
            if ui.add(Button::quiet(Icon::Back, "Cancel")).clicked() {
                self.error = None;
                self.forget = None;
            }
        });
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn last_used(used: u64, now: u64) -> String {
    if used == 0 {
        return "Not used yet".into();
    }
    match now.saturating_sub(used) / 86_400 {
        0 => "Used today".into(),
        1 => "Used yesterday".into(),
        days @ 2..60 => format!("Used {days} days ago"),
        days => format!("Used {} months ago", days / 30),
    }
}

/// Brings a form that just opened into view.
fn reveal(ui: &mut Ui, fresh: &mut bool) {
    if std::mem::take(fresh) {
        ui.scroll_to_cursor(Some(Align::TOP));
        ui.ctx().request_repaint_after(Duration::from_millis(50));
    }
}

/// A heading inside a card.
fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(8.);
    ui.label(egui::RichText::new(text).strong());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_use_is_said_in_days() {
        let day = 86_400;
        assert_eq!(last_used(0, 100 * day), "Not used yet");
        assert_eq!(last_used(100 * day - 5, 100 * day), "Used today");
        assert_eq!(last_used(99 * day, 100 * day), "Used yesterday");
        assert_eq!(last_used(90 * day, 100 * day), "Used 10 days ago");
        assert_eq!(last_used(day, 100 * day), "Used 3 months ago");
    }
}
