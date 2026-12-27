use super::status::{SharedStatus, Status};
use super::*;

#[test]
fn hover_labels_reflect_live_states_and_only_include_present_battery() {
    let mut status = Status {
        network: Reach::Offline.into(),
        audio: Some(Audio {
            volume: 37,
            muted: true,
        }),
        battery: None,
    };
    assert_eq!(
        status.hover_label(),
        "Network: Offline\nVolume: Muted (37%)"
    );
    status.network = Reach::Unknown.into();
    status.audio = None;
    status.battery = Some(Battery {
        percent: Some(19),
        power: BatteryPower::OnBattery,
        minutes: None,
    });
    assert_eq!(
        status.hover_label(),
        "Network: Status unavailable\nVolume: Unavailable\nBattery: 19% · On battery",
    );
}

#[test]
fn month_navigates_across_year_end() {
    let january = Month {
        year: 2027,
        month: 1,
    };
    let december = january.shift(-1);
    assert_eq!((december.year, december.month), (2026, 12));
    assert!(december.shift(1) == january);
}

#[test]
fn calendar_matches_gregorian_dates() {
    assert_eq!(
        Month {
            year: 2026,
            month: 12
        }
        .first_weekday(),
        1
    );
    assert_eq!(
        Month {
            year: 2024,
            month: 2
        }
        .first_weekday(),
        3
    );
    assert_eq!(
        Month {
            year: 2024,
            month: 2
        }
        .days(),
        29
    );
    assert_eq!(
        Month {
            year: 2100,
            month: 2
        }
        .days(),
        28
    );
}

#[test]
fn selected_date_movement_crosses_months_and_clamps_to_valid_days() {
    let date = |year, month, day| Date {
        month: Month { year, month },
        day,
    };
    assert_eq!(date(2024, 3, 1).shift_days(-1), date(2024, 2, 29));
    assert_eq!(date(2026, 12, 31).shift_days(7), date(2027, 1, 7));
    assert_eq!(date(2026, 1, 31).shift_month(1), date(2026, 2, 28));
    assert_eq!(date(1, 1, 2).shift_days(-7), date(1, 1, 1));
    assert_eq!(date(9999, 12, 30).shift_days(7), date(9999, 12, 31));
    assert_eq!(date(2026, 12, 15).label(), "Tue, 15 December 2026");
}

#[test]
fn only_plain_vertical_wheel_input_moves_volume() {
    let event = |unit, x, y, modifiers| Event::MouseWheel {
        unit,
        delta: vec2(x, y),
        phase: egui::TouchPhase::Move,
        modifiers,
    };
    assert_eq!(
        volume_scroll_lines(&event(MouseWheelUnit::Line, 0.0, 1.0, Modifiers::NONE)),
        Some(1.0)
    );
    assert_eq!(
        volume_scroll_lines(&event(MouseWheelUnit::Point, 0.0, -20.0, Modifiers::NONE)),
        Some(-0.5)
    );
    assert_eq!(
        volume_scroll_lines(&event(MouseWheelUnit::Line, 2.0, 1.0, Modifiers::NONE)),
        None
    );
    assert_eq!(
        volume_scroll_lines(&event(MouseWheelUnit::Line, 0.0, 1.0, Modifiers::CTRL)),
        None
    );
    assert_eq!(
        volume_scroll_lines(&event(MouseWheelUnit::Page, 0.0, 1.0, Modifiers::NONE)),
        None
    );
}

#[test]
fn rapid_volume_requests_keep_the_latest_value_during_worker_refresh() {
    let status = |volume| Status {
        audio: Some(Audio {
            volume,
            muted: true,
        }),
        ..Default::default()
    };
    let mut state = SharedStatus {
        status: status(30),
        ..Default::default()
    };
    assert_eq!(
        state.update_volume(|volume| volume + 2).unwrap().0.volume,
        32
    );
    let previous_write = mem::take(&mut state.pending);
    assert_eq!(
        state.update_volume(|volume| volume + 2).unwrap().0.volume,
        34
    );
    state.publish(status(previous_write.volume.unwrap()));
    assert_eq!(state.status.audio.unwrap().volume, 34);
    assert!(state.status.audio.unwrap().muted);
    state.publish(Status::default());
    assert_eq!(state.status.audio.unwrap().volume, 34);
    assert_eq!(state.pending.volume, Some(34));
    mem::take(&mut state.pending);
    state.publish(status(34));
    assert_eq!(state.status.audio.unwrap().volume, 34);
}

#[test]
fn the_battery_text_is_what_was_chosen() {
    let mut battery = Battery {
        percent: Some(64),
        power: BatteryPower::OnBattery,
        minutes: Some(135),
    };
    assert_eq!(battery.text(BatteryText::None), None);
    assert_eq!(battery.text(BatteryText::Percent).unwrap(), "64%");
    assert_eq!(battery.text(BatteryText::TimeLeft).unwrap(), "2:15");
    battery.minutes = Some(5);
    assert_eq!(battery.text(BatteryText::TimeLeft).unwrap(), "0:05");
    battery.minutes = None;
    assert_eq!(battery.text(BatteryText::TimeLeft).unwrap(), "64%");
    battery.percent = None;
    assert_eq!(battery.text(BatteryText::Percent), None);
}

#[test]
fn the_network_is_named_with_its_kind_and_vpn() {
    let network = Network {
        reach: Reach::Limited,
        link: Link::Wifi(2),
        vpn: true,
    };
    assert_eq!(
        network.label(),
        "Wi-Fi with a fair signal, Limited internet access, VPN on"
    );
}
