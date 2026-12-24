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

fn card<R>(ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> R) -> R {
    let p = wiz_ui::palette(ui.ctx());
    let result = egui::Frame::new()
        .fill(p.surface)
        .stroke(egui::Stroke::new(1.0_f32, p.line))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(
            wiz_ui::metrics::CARD_PADDING as i8,
            8,
        ))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            draw(ui)
        })
        .inner;
    ui.add_space(3.0);
    result
}

fn heading(ui: &mut Ui, title: &str) {
    let p = wiz_ui::palette(ui.ctx());
    ui.label(
        fonts::weight(ui.ctx(), title, fonts::HEADING)
            .size(15.0)
            .color(p.text),
    );
    ui.add_space(2.0);
}

fn secondary(text: impl Into<String>, color: Color32) -> RichText {
    RichText::new(text).size(12.0).color(color)
}

fn adapter_card(ui: &mut Ui, adapter: &Adapter) -> Option<String> {
    let p = wiz_ui::palette(ui.ctx());
    card(ui, |ui| {
        let summary = format!("{} · {}", adapter.name, adapter.status);
        // CollapsingHeader uses an unwrapped title by default.
        let title_width =
            ui.available_width() - ui.spacing().indent - ui.spacing().button_padding.x;
        let title =
            egui::WidgetText::from(fonts::weight(ui.ctx(), summary, fonts::LABEL).size(13.0))
                .into_galley(
                    ui,
                    Some(egui::TextWrapMode::Wrap),
                    title_width.max(0.0),
                    egui::TextStyle::Button,
                );
        egui::CollapsingHeader::new(title)
            .id_salt((adapter.kind, adapter.index))
            .show(ui, |ui| {
                let addresses = joined(&adapter.addresses);
                let gateways = joined(&adapter.gateways);
                let speed = link_speed(adapter);
                for (title, value) in [
                    ("Type", adapter.kind.label()),
                    ("IPv4", addresses.as_str()),
                    ("IPv4 gateway", gateways.as_str()),
                    ("Link speed", speed.as_str()),
                ] {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(secondary(title, p.muted));
                        ui.label(secondary(value, p.text));
                    });
                }
                ui.add(Button::quiet(Icon::Copy, "Copy details")).clicked().then(|| {
                    format!(
                        "{} ({})\nStatus: {}\nIPv4: {addresses}\nIPv4 gateway: {gateways}\nLink speed: {speed}",
                        adapter.name,
                        adapter.kind.label(),
                        adapter.status
                    )
                })
            })
            .body_returned
            .flatten()
    })
}

pub fn sample(ui: &mut Ui) {
    let _ = Network {
        discover: true,
        snapshot: Some(native::sample()),
        ..Default::default()
    }
    .draw(ui);
}

fn joined<T: Display>(values: &[T]) -> String {
    if values.is_empty() {
        "Unavailable".into()
    } else {
        values
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn speed_label(speed: u64) -> String {
    match speed {
        0 | u64::MAX => "Unavailable".into(),
        1_000_000_000.. => format!("{} Gbps", speed as f64 / 1_000_000_000.0),
        1_000_000.. => format!("{} Mbps", speed as f64 / 1_000_000.0),
        1_000.. => format!("{} Kbps", speed as f64 / 1_000.0),
        _ => format!("{speed} bps"),
    }
}

fn link_speed(adapter: &Adapter) -> String {
    if !adapter.connected {
        return "Unavailable".into();
    }
    let receive = speed_label(adapter.receive_speed);
    if adapter.receive_speed == adapter.transmit_speed {
        receive
    } else {
        let transmit = speed_label(adapter.transmit_speed);
        format!("Receive {receive} · Transmit {transmit}")
    }
}

fn wifi_card(
    ui: &mut Ui,
    row: &Nearby,
    interface: InterfaceId,
    confirmation: bool,
    enabled: bool,
    #[cfg(target_os = "linux")] flows: bool,
    #[cfg(target_os = "linux")] password: &native::PasswordField,
) -> Option<UiAction> {
    let p = wiz_ui::palette(ui.ctx());
    card(ui, |ui| {
        let action = ui
            .horizontal(|ui| {
                let width = if confirmation {
                    ui.available_width()
                } else {
                    (ui.available_width() - 144.).max(120.)
                };
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 38.),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.spacing_mut().item_spacing.y = 3.;
                        ui.set_width(width);
                        ui.add(
                            egui::Label::new(
                                fonts::weight(ui.ctx(), &row.name, fonts::LABEL)
                                    .size(13.5)
                                    .color(p.text),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&row.name);
                        let state = if row.connected {
                            "Connected · "
                        } else if row.is_saved() {
                            "Saved · "
                        } else {
                            ""
                        };
                        ui.label(secondary(
                            format!("{state}{} · {}%", row.security(), row.signal),
                            if row.connected { p.accent } else { p.muted },
                        ));
                        if let Some(profile) = row.profile_label() {
                            ui.label(secondary(format!("Profile {profile}"), p.muted));
                        }
                    },
                );
                if confirmation {
                    return None;
                }
                match row.action() {
                    WifiAction::Disconnect => ui
                        .add_enabled(enabled, Button::quiet(Icon::Close, "Disconnect"))
                        .clicked()
                        .then(|| UiAction::Confirm(interface, row.key.clone())),
                    WifiAction::Connect => ui
                        .add_enabled(enabled, Button::secondary(Icon::Link, "Connect"))
                        .clicked()
                        .then(|| UiAction::Request(Request::Connect(interface, row.key.clone()))),
                    #[cfg(target_os = "linux")]
                    WifiAction::Password => ui
                        .add_enabled(enabled, Button::secondary(Icon::Link, "Connect"))
                        .clicked()
                        .then(|| UiAction::Confirm(interface, row.key.clone())),
                    // In the settings page our own form takes the place of the
                    // system's window.
                    #[cfg(target_os = "linux")]
                    WifiAction::WindowsSettings if flows => match row.company_ssid() {
                        Some(ssid) => ui
                            .add_enabled(enabled, Button::secondary(Icon::Link, "Sign in…"))
                            .clicked()
                            .then(|| UiAction::SignIn(ssid.to_vec())),
                        None => {
                            ui.label(secondary("Old security, not supported", p.muted));
                            None
                        }
                    },
                    WifiAction::WindowsSettings => ui
                        .add(Button::quiet(
                            Icon::Open,
                            if cfg!(windows) {
                                "Windows…"
                            } else {
                                "Settings…"
                            },
                        ))
                        .on_hover_text(if cfg!(windows) {
                            "Open Windows Wi-Fi to join this network"
                        } else {
                            "Open network settings to join this network"
                        })
                        .clicked()
                        .then_some(UiAction::Open(Page::Wifi)),
                }
            })
            .inner;

        #[cfg(target_os = "linux")]
        if confirmation && row.action() == WifiAction::Password {
            return password.ask(ui, row, enabled).map(|answer| match answer {
                Some(secret) => {
                    UiAction::Request(Request::Join(interface, row.key.clone(), secret))
                }
                None => UiAction::Cancel,
            });
        }

        if confirmation {
            ui.label(secondary(
                "Disconnect this Wi-Fi adapter from this network?",
                p.text,
            ));
            return ui
                .horizontal_wrapped(|ui| {
                    let confirm = ui
                        .add_enabled(enabled, Button::primary(Icon::Close, "Disconnect"))
                        .clicked();
                    let cancel = ui.add(Button::quiet(Icon::Back, "Cancel")).clicked();
                    if confirm {
                        Some(UiAction::Request(Request::Disconnect(
                            interface,
                            row.key.clone(),
                        )))
                    } else {
                        cancel.then_some(UiAction::Cancel)
                    }
                })
                .inner;
        }

        action
    })
}

fn wifi_error(ui: &mut Ui, error: WifiError, flows: bool) -> Option<UiAction> {
    let p = wiz_ui::palette(ui.ctx());
    card(ui, |ui| {
        ui.label(secondary(error.message(), p.muted));
        ui.horizontal_wrapped(|ui| {
            let windows = !flows
                && ui
                    .add(Button::quiet(
                        Icon::Settings,
                        if cfg!(windows) {
                            "Open Windows Wi-Fi"
                        } else {
                            "Open Wi-Fi settings"
                        },
                    ))
                    .clicked();
            let location = cfg!(windows)
                && error == WifiError::AccessDenied
                && ui
                    .add(Button::quiet(Icon::Settings, "Location settings"))
                    .clicked();
            if location {
                Some(UiAction::Open(Page::Location))
            } else {
                windows.then_some(UiAction::Open(Page::Wifi))
            }
        })
        .inner
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use native::Kind;
    use std::net::Ipv4Addr;

    fn adapter() -> Adapter {
        Adapter {
            index: 1,
            name: "Example Ethernet adapter used for an offline layout test".into(),
            kind: Kind::Ethernet,
            connected: true,
            status: "Connected",
            addresses: vec![Ipv4Addr::new(192, 0, 2, 1)],
            gateways: vec![Ipv4Addr::new(192, 0, 2, 254)],
            receive_speed: 2_500_000_000,
            transmit_speed: 1_000_000_000,
        }
    }

    #[test]
    fn opening_or_refreshing_the_panel_does_not_request_wifi_location() {
        let mut network = Network::default();
        assert!(matches!(network.status_request(false), Request::Adapters));
        assert!(matches!(network.status_request(true), Request::Adapters));
        network.discover = true;
        assert!(matches!(network.status_request(true), Request::Refresh));
        assert!(matches!(network.status_request(false), Request::Read));
    }
    #[test]
    fn link_speed_labels_handle_asymmetry_and_disconnected_adapters() {
        let mut row = adapter();
        assert_eq!(link_speed(&row), "Receive 2.5 Gbps · Transmit 1 Gbps");
        row.receive_speed = 1_000_000_000;
        assert_eq!(link_speed(&row), "1 Gbps");
        row.connected = false;
        assert_eq!(link_speed(&row), "Unavailable");
        assert_eq!(speed_label(u64::MAX), "Unavailable");
    }

    #[test]
    fn network_pane_fits_flyout_and_settings_with_wifi_access_denied() {
        for (width, height) in [(320.0, 300.0), (900.0, 460.0)] {
            let ctx = egui::Context::default();
            let mut network = Network {
                snapshot: Some(Snapshot {
                    adapters: Ok((1..=16)
                        .map(|index| Adapter { index, ..adapter() })
                        .collect()),
                    wifi: Err(WifiError::AccessDenied),
                }),
                last_read: Some(Instant::now()),
                ..Network::default()
            };
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, height),
                )),
                ..egui::RawInput::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                let bounds = ui.max_rect();
                network.show(ui);
                assert!(ui.min_rect().right() <= bounds.right() + 1.0);
                assert!(ui.min_rect().bottom() <= bounds.bottom() + 1.0);
            });
        }
    }
}
