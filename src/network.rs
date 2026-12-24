//! Network controls shared by the tray flyout and the full settings window.
#[cfg_attr(target_os = "linux", path = "linux/network.rs")]
mod native;

use std::fmt::Display;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText, Ui};
use wiz_ui::{Button, fonts, icons::Icon};

use native::{
    Adapter, InterfaceId, Nearby, NetworkKey, Page, Request, Snapshot, Update, Wifi, WifiAction,
    WifiError,
};

const READ_INTERVAL: Duration = Duration::from_secs(15);
const SOON_INTERVAL: Duration = Duration::from_secs(2);

mod cards;
pub use cards::sample;
use cards::{adapter_card, card, heading, secondary, wifi_card, wifi_error};

#[derive(Default)]
pub struct Network {
    discover: bool,
    snapshot: Option<Snapshot>,
    pending: Option<Pending>,
    last_read: Option<Instant>,
    message: Option<String>,
    /// A company network the person wants to sign in to.
    #[cfg(target_os = "linux")]
    wanted: Option<Vec<u8>>,
    /// Quick reads left after the radios changed, while they come up.
    soon: u8,
    confirm: Option<(InterfaceId, NetworkKey)>,
    #[cfg(target_os = "linux")]
    password: native::PasswordField,
}

struct Pending {
    result: Receiver<Update>,
    progress: &'static str,
    quiet: bool,
}

impl Network {
    fn status_request(&self, refresh: bool) -> Request {
        match (self.discover, refresh) {
            (false, _) => Request::Adapters,
            (true, false) => Request::Read,
            (true, true) => Request::Refresh,
        }
    }

    /// The name of the company network whose "Sign in" was pressed.
    #[cfg(target_os = "linux")]
    pub fn wanted_company(&mut self) -> Option<Vec<u8>> {
        self.wanted.take()
    }

    /// Reads again at once, because a radio was switched.
    #[cfg(target_os = "linux")]
    pub fn radios_changed(&mut self) {
        // A running action reads the list itself when it is done.
        if self.pending.as_ref().is_none_or(|pending| pending.quiet) {
            self.pending = None;
            self.last_read = None;
            self.confirm = None;
        }
        self.soon = 4;
    }

    fn interval(&self) -> Duration {
        if self.soon > 0 {
            SOON_INTERVAL
        } else {
            READ_INTERVAL
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        // Listing networks on Linux raises no consent prompt, so just do it.
        self.discover |= cfg!(target_os = "linux");
        self.receive();
        if self.pending.is_none()
            && self.confirm.is_none()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= self.interval())
        {
            self.soon = self.soon.saturating_sub(1);
            self.start(ui, self.status_request(false));
        }
        if let Some(last) = self.last_read
            && self.pending.is_none()
            && self.confirm.is_none()
        {
            ui.ctx()
                .request_repaint_after(self.interval().saturating_sub(last.elapsed()));
        }

        if let Some(action) = self.draw(ui) {
            self.apply(ui, action);
            ui.ctx().request_repaint();
        }
    }
    fn draw(&self, ui: &mut Ui) -> Option<UiAction> {
        let p = wiz_ui::palette(ui.ctx());
        // The settings page on Linux already scrolls, and has a form of its own
        // for what other systems do in their window.
        let flows = cfg!(target_os = "linux")
            && ui
                .stack()
                .iter()
                .any(|level| level.kind() == Some(egui::UiKind::ScrollArea));
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.pending.is_none(),
                    Button::secondary(Icon::Refresh, "Refresh"),
                )
                .clicked()
            {
                action = Some(UiAction::Request(self.status_request(true)));
            }
            // Inside the settings page this would only open itself.
            if !flows
                && ui
                    .add(Button::quiet(
                        Icon::Settings,
                        if cfg!(windows) {
                            "Windows network settings"
                        } else {
                            "Network settings"
                        },
                    ))
                    .clicked()
            {
                action = Some(UiAction::Open(Page::Network));
            }
        });
        if let Some(pending) = &self.pending
            && !pending.quiet
        {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(secondary(pending.progress, p.muted));
            });
        } else if let Some(message) = &self.message {
            ui.label(secondary(message, p.muted));
        }
        ui.add_space(6.0);

        let mut content = |ui: &mut Ui| {
            if let Some(snapshot) = &self.snapshot
                && let Some(next) = self.content(ui, snapshot, flows)
            {
                action = Some(next);
            }
        };
        if flows {
            content(ui);
        } else {
            egui::ScrollArea::vertical()
                .id_salt("network-content")
                .auto_shrink([false, false])
                .max_height(ui.available_height())
                .show(ui, content);
        }

        action
    }

    fn content(&self, ui: &mut Ui, snapshot: &Snapshot, flows: bool) -> Option<UiAction> {
        let p = wiz_ui::palette(ui.ctx());
        heading(ui, "Adapters");
        let mut action = None;
        match &snapshot.adapters {
            Ok(rows) if rows.is_empty() => {
                ui.label(secondary("No Ethernet or Wi-Fi adapters found.", p.muted));
            }
            Ok(rows) => {
                // Show the default routes first. Virtual and inactive links can
                // otherwise push the first nearby network many screens away.
                let count = rows
                    .iter()
                    .take_while(|r| r.connected && !r.gateways.is_empty())
                    .count()
                    .clamp(1, 3);
                for adapter in rows.iter().take(count) {
                    if let Some(details) = adapter_card(ui, adapter) {
                        action = Some(UiAction::Copy(details));
                    }
                }
                if rows.len() > count {
                    ui.collapsing(format!("Other adapters ({})", rows.len() - count), |ui| {
                        for adapter in &rows[count..] {
                            if let Some(details) = adapter_card(ui, adapter) {
                                action = Some(UiAction::Copy(details));
                            }
                        }
                    });
                }
            }
            Err(code) => {
                ui.label(secondary(
                    if cfg!(windows) {
                        format!("Could not read adapter status (Windows error {code}).")
                    } else {
                        "Could not read adapter status from NetworkManager.".into()
                    },
                    p.muted,
                ));
            }
        }

        ui.add_space(10.0);
        heading(ui, "Nearby Wi-Fi");
        match &snapshot.wifi {
            Ok(interfaces) if interfaces.is_empty() => {
                ui.label(secondary("No Wi-Fi interfaces are available.", p.muted));
            }
            Ok(_) if !self.discover => {
                card(ui, |ui| {
                    ui.label("Windows may ask for location access to list nearby Wi-Fi networks.");
                    ui.add_space(5.);
                    if ui
                        .add_enabled(
                            self.pending.as_ref().is_none_or(|pending| pending.quiet),
                            Button::secondary(Icon::Network, "Show nearby networks"),
                        )
                        .clicked()
                    {
                        action = Some(UiAction::Discover);
                    }
                });
            }
            Ok(interfaces) => {
                for interface in interfaces {
                    if let Some(next) = self.wifi_section(ui, interface, flows) {
                        action = Some(next);
                    }
                }
            }
            Err(error) => {
                if let Some(next) = wifi_error(ui, *error, flows) {
                    action = Some(next);
                }
            }
        }
        action
    }

    fn wifi_section(&self, ui: &mut Ui, interface: &Wifi, flows: bool) -> Option<UiAction> {
        let p = wiz_ui::palette(ui.ctx());
        ui.push_id(interface.id, |ui| {
            ui.label(secondary(
                format!("{} · {}", interface.name, interface.status),
                p.muted,
            ));
            let mut action = None;
            match &interface.networks {
                Ok(networks) => {
                    if networks.is_empty() {
                        ui.label(secondary("No nearby networks found.", p.muted));
                    }
                    if let Some(error) = interface.scan_error {
                        ui.label(secondary(
                            if cfg!(windows) {
                                "Showing the last network list from Windows."
                            } else {
                                "Showing the last network list."
                            },
                            p.muted,
                        ));
                        action = wifi_error(ui, error, flows);
                    }
                    for row in networks {
                        let confirmation = self
                            .confirm
                            .as_ref()
                            .is_some_and(|(id, key)| *id == interface.id && *key == row.key);
                        let enabled = self.pending.as_ref().is_none_or(|pending| pending.quiet);
                        if let Some(next) = ui
                            .push_id(&row.key, |ui| {
                                wifi_card(
                                    ui,
                                    row,
                                    interface.id,
                                    confirmation,
                                    enabled,
                                    #[cfg(target_os = "linux")]
                                    flows,
                                    #[cfg(target_os = "linux")]
                                    &self.password,
                                )
                            })
                            .inner
                        {
                            action = Some(next);
                        }
                    }
                }
                Err(error) => action = wifi_error(ui, *error, flows),
            }
            action
        })
        .inner
    }

    fn apply(&mut self, ui: &Ui, action: UiAction) {
        // A typed password never outlives the box it was typed in.
        #[cfg(target_os = "linux")]
        if !matches!(action, UiAction::Copy(_)) {
            self.password.clear(ui.ctx());
        }
        match action {
            UiAction::Discover => {
                self.discover = true;
                self.message = None;
                self.start(ui, Request::Refresh);
            }
            UiAction::Request(request) => {
                self.confirm = None;
                self.message = None;
                self.start(ui, request);
            }
            UiAction::Confirm(interface, key) => self.confirm = Some((interface, key)),
            UiAction::Cancel => self.confirm = None,
            #[cfg(target_os = "linux")]
            UiAction::SignIn(ssid) => self.wanted = Some(ssid),
            UiAction::Copy(details) => {
                ui.ctx().copy_text(details);
                self.message = Some("Adapter details copied.".into());
            }
            UiAction::Open(page) => {
                if !native::open_settings(page) {
                    self.message = Some(
                        if cfg!(windows) {
                            "Could not open Windows Settings."
                        } else {
                            "Could not open network settings."
                        }
                        .into(),
                    );
                }
            }
        }
    }

    fn start(&mut self, ui: &Ui, request: Request) {
        // A quiet status read can finish after a user action starts. Dropping its
        // receiver means it can never replace the result of the newer request.
        let (sender, result) = mpsc::channel();
        let progress = request.progress();
        let quiet = self.snapshot.is_some() && matches!(request, Request::Read | Request::Adapters);
        let ctx = ui.ctx().clone();
        let viewport = ctx.viewport_id();
        let task = thread::Builder::new()
            .name("network-status".into())
            .spawn(move || {
                let _ = sender.send(native::run(request));
                ctx.request_repaint_of(viewport);
            });
        if task.is_err() {
            self.last_read = Some(Instant::now());
            self.message = Some("Could not start the network worker. Try Refresh.".into());
        } else {
            self.pending = Some(Pending {
                result,
                progress,
                quiet,
            });
        }
    }

    fn receive(&mut self) {
        let Some(pending) = &self.pending else { return };
        match pending.result.try_recv() {
            Ok(update) => {
                if !pending.quiet {
                    self.message = update.message;
                }
                self.snapshot = Some(update.snapshot);
                if self.confirm.as_ref().is_some_and(|(id, key)| {
                    !self
                        .snapshot
                        .as_ref()
                        .is_some_and(|snapshot| can_disconnect(snapshot, *id, key))
                }) {
                    self.confirm = None;
                    self.message = Some("The Wi-Fi connection changed.".into());
                }
            }
            Err(TryRecvError::Disconnected) => {
                self.message = Some("The network worker stopped. Try Refresh.".into());
            }
            Err(TryRecvError::Empty) => return,
        }
        self.pending = None;
        self.last_read = Some(Instant::now());
    }
}

fn can_disconnect(snapshot: &Snapshot, id: InterfaceId, key: &NetworkKey) -> bool {
    snapshot
        .wifi
        .as_ref()
        .ok()
        .and_then(|interfaces| interfaces.iter().find(|interface| interface.id == id))
        .and_then(|interface| interface.networks.as_ref().ok())
        .is_some_and(|rows| {
            rows.iter()
                .any(|row| row.key == *key && (row.connected || asks_password(row)))
        })
}

fn asks_password(row: &Nearby) -> bool {
    #[cfg(target_os = "linux")]
    return row.action() == WifiAction::Password;
    #[cfg(not(target_os = "linux"))]
    {
        let _ = row;
        false
    }
}

enum UiAction {
    Discover,
    Request(Request),
    Confirm(InterfaceId, NetworkKey),
    Cancel,
    #[cfg(target_os = "linux")]
    SignIn(Vec<u8>),
    Copy(String),
    Open(Page),
}

#[cfg(test)]
mod tests;
