//! Volume, network and battery state for the taskbar.
use super::{Battery, BatteryPower};
use crate::control::{self, Charge};
use crate::tray::Network;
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
        minutes: time(battery.charge),
        power: match battery.charge {
            Charge::Charging => BatteryPower::Charging,
            Charge::PluggedIn => BatteryPower::PluggedIn,
            Charge::OnBattery => BatteryPower::OnBattery,
            Charge::Unknown => BatteryPower::Unknown,
        },
    })
}

/// UPower's display device counts all batteries of the computer together.
fn time(charge: Charge) -> Option<u32> {
    let name = match charge {
        Charge::Charging => "TimeToFull",
        Charge::OnBattery => "TimeToEmpty",
        Charge::PluggedIn | Charge::Unknown => return None,
    };
    let device = control::system_bus()
        .and_then(|bus| {
            control::properties(
                &bus,
                "org.freedesktop.UPower",
                "/org/freedesktop/UPower/devices/DisplayDevice",
                "org.freedesktop.UPower.Device",
            )
        })
        .ok()?;
    minutes(device.get(name)?.downcast_ref::<i64>().ok()?)
}

/// UPower says 0 while it does not know yet.
fn minutes(seconds: i64) -> Option<u32> {
    u32::try_from(seconds / 60)
        .ok()
        .filter(|&minutes| minutes > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_that_is_not_known_is_left_out() {
        assert_eq!(minutes(8100), Some(135));
        assert_eq!(minutes(0), None);
        assert_eq!(minutes(-5), None);
    }
}
