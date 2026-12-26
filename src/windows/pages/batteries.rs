//! How full the battery is, how worn, and which apps keep the processor busy.
use windows::Devices::Power::Battery as Report;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[path = "batteries/busy.rs"]
mod busy;

/// Charging cannot be stopped from here.
pub const LIMITS: &[u8] = &[];

#[derive(Clone, Debug, PartialEq)]
pub struct Battery {
    pub name: String,
    pub percent: f32,
    pub state: String,
    /// What is left of the capacity it had when it was new.
    pub health: Option<u8>,
    pub cycles: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub batteries: Vec<Battery>,
    pub limit: Option<u8>,
    /// Names with the share of the processor they used since the last look.
    pub busy: Vec<(String, u8)>,
}

pub fn read() -> Status {
    let mut power = SYSTEM_POWER_STATUS::default();
    // SAFETY: a room of this function.
    let known = unsafe { GetSystemPowerStatus(&mut power) } != 0;
    let Some(mut battery) = known.then(|| battery(&power)).flatten() else {
        return Status::default();
    };
    battery.health = capacities().and_then(|(design, full)| health(design, full));
    Status {
        batteries: vec![battery],
        limit: None,
        busy: busy::look(),
    }
}

pub fn set_limit(_: u8) -> Result<(), String> {
    Err("Charging cannot be limited here.".into())
}

/// `None` on a computer without a battery, and when the charge is not known.
fn battery(power: &SYSTEM_POWER_STATUS) -> Option<Battery> {
    if power.BatteryFlag == 128 || power.BatteryLifePercent > 100 {
        return None;
    }
    let charging = power.BatteryFlag != 255 && power.BatteryFlag & 8 != 0;
    let left = power.BatteryLifeTime;
    let state = match power.ACLineStatus {
        0 if left != u32::MAX && left >= 60 => format!("In use, {} left", duration(left)),
        0 => "In use".into(),
        1 if charging => "Charging".into(),
        1 if power.BatteryLifePercent == 100 => "Full".into(),
        1 => "Plugged in, not charging".into(),
        _ => String::new(),
    };
    Some(Battery {
        name: "Battery".into(),
        percent: f32::from(power.BatteryLifePercent),
        state,
        health: None,
        cycles: None,
    })
}

fn duration(seconds: u32) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// What all batteries held when new, and hold now.
fn capacities() -> Option<(i32, i32)> {
    let report = Report::AggregateBattery().ok()?.GetReport().ok()?;
    let design = report.DesignCapacityInMilliwattHours().ok()?.Value().ok()?;
    let full = report
        .FullChargeCapacityInMilliwattHours()
        .ok()?
        .Value()
        .ok()?;
    Some((design, full))
}

fn health(design: i32, full: i32) -> Option<u8> {
    (design > 0 && full > 0).then(|| (i64::from(full) * 100 / i64::from(design)).min(100) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn power(line: u8, flag: u8, percent: u8, left: u32) -> SYSTEM_POWER_STATUS {
        SYSTEM_POWER_STATUS {
            ACLineStatus: line,
            BatteryFlag: flag,
            BatteryLifePercent: percent,
            BatteryLifeTime: left,
            ..Default::default()
        }
    }

    #[test]
    fn the_state_of_a_battery_is_said_in_words() {
        let state = |power| battery(&power).map(|battery| battery.state);
        assert_eq!(
            state(power(0, 0, 50, 5_400)).as_deref(),
            Some("In use, 1 h 30 min left")
        );
        assert_eq!(state(power(0, 0, 50, u32::MAX)).as_deref(), Some("In use"));
        assert_eq!(
            state(power(1, 8, 50, u32::MAX)).as_deref(),
            Some("Charging")
        );
        assert_eq!(state(power(1, 1, 100, u32::MAX)).as_deref(), Some("Full"));
        assert_eq!(state(power(1, 128, 255, u32::MAX)), None);
    }

    #[test]
    fn a_worn_battery_holds_less_than_it_did() {
        assert_eq!(health(50_000, 40_000), Some(80));
        assert_eq!(health(50_000, 51_000), Some(100));
        assert_eq!(health(0, 40_000), None);
    }

    #[test]
    fn this_computer_can_be_read() {
        assert!(read().batteries.len() <= 1);
    }
}
