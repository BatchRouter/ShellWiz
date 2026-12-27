use super::cards::{link_speed, speed_label};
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
