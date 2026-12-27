//! The cards for adapters and nearby networks.
use super::*;
pub(super) fn card<R>(ui: &mut Ui, draw: impl FnOnce(&mut Ui) -> R) -> R {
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

pub(super) fn heading(ui: &mut Ui, title: &str) {
    let p = wiz_ui::palette(ui.ctx());
    ui.label(
        fonts::weight(ui.ctx(), title, fonts::HEADING)
            .size(15.0)
            .color(p.text),
    );
    ui.add_space(2.0);
}

pub(super) fn secondary(text: impl Into<String>, color: Color32) -> RichText {
    RichText::new(text).size(12.0).color(color)
}

pub(super) fn adapter_card(ui: &mut Ui, adapter: &Adapter) -> Option<String> {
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

pub(super) fn speed_label(speed: u64) -> String {
    match speed {
        0 | u64::MAX => "Unavailable".into(),
        1_000_000_000.. => format!("{} Gbps", speed as f64 / 1_000_000_000.0),
        1_000_000.. => format!("{} Mbps", speed as f64 / 1_000_000.0),
        1_000.. => format!("{} Kbps", speed as f64 / 1_000.0),
        _ => format!("{speed} bps"),
    }
}

pub(super) fn link_speed(adapter: &Adapter) -> String {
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

pub(super) fn wifi_card(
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

pub(super) fn wifi_error(ui: &mut Ui, error: WifiError, flows: bool) -> Option<UiAction> {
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
