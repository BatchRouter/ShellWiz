//! Volume, network and battery state for the taskbar.
use super::{Battery, BatteryPower, Network};
use crate::control::{self, Charge};
pub(super) use speakers::Speakers;

#[path = "speakers.rs"]
mod speakers;
#[path = "tray_network.rs"]
mod tray_network;

pub(super) fn network() -> Network {
    tray_network::network()
}

pub(super) fn battery() -> Option<Battery> {
    let battery = control::battery()?;
    Some(Battery {
        percent: battery.percent,
        power: match battery.charge {
            Charge::Charging => BatteryPower::Charging,
            Charge::PluggedIn => BatteryPower::PluggedIn,
            Charge::OnBattery => BatteryPower::OnBattery,
            Charge::Unknown => BatteryPower::Unknown,
        },
    })
}
