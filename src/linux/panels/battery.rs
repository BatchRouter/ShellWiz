//! Batteries from UPower and the power mode from its profiles service.
use super::{Device, Read};
use crate::control::{self, Properties};
use crate::panels::MODES;
use wiz_ui::Icon;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

mod busy;
pub use busy::Watch;

const SERVICE: &str = "org.freedesktop.UPower";

fn devices() -> zbus::Result<Vec<Properties>> {
    let bus = control::system_bus()?;
    let paths: Vec<OwnedObjectPath> = bus
        .call_method(
            Some(SERVICE),
            "/org/freedesktop/UPower",
            Some(SERVICE),
            "EnumerateDevices",
            &(),
        )?
        .body()
        .deserialize()?;
    // One that was just unplugged is no reason to hide the others.
    Ok(paths
        .iter()
        .filter_map(|path| {
            control::properties(&bus, SERVICE, path, "org.freedesktop.UPower.Device").ok()
        })
        .collect())
}

pub fn read() -> Read {
    let modes = modes();
    Read {
        devices: batteries(&devices().unwrap_or_default()),
        mode: modes.as_ref().map_or("", |(mode, _)| mode),
        modes: modes.map(|(_, offered)| offered).unwrap_or_default(),
    }
}

fn label(profile: &str) -> Option<&'static str> {
    MODES
        .iter()
        .find(|(name, _)| *name == profile)
        .map(|(_, label)| *label)
}

/// The current mode and those this computer has.
fn modes() -> Option<(&'static str, Vec<&'static str>)> {
    let current = label(&crate::power::read_mode().ok()?)?;
    let performance = crate::power::has_performance();
    let offered = MODES
        .iter()
        .filter(|(name, _)| performance || *name != "performance")
        .map(|(_, label)| *label)
        .collect();
    Some((current, offered))
}

pub fn set_mode(wanted: &str) -> Result<(), ()> {
    let (profile, _) = MODES.iter().find(|(_, label)| *label == wanted).ok_or(())?;
    crate::power::write_mode(profile).map_err(drop)
}

fn number<T: TryFrom<OwnedValue>>(device: &Properties, name: &str) -> Option<T> {
    T::try_from(device.get(name)?.try_clone().ok()?).ok()
}

/// The computer's own batteries first, then everything else with a charge.
fn batteries(devices: &[Properties]) -> Vec<Device> {
    let kind = |device: &Properties| number::<u32>(device, "Type");
    let mut found: Vec<&Properties> = devices
        .iter()
        .filter(|device| number(device, "IsPresent") != Some(false))
        // A plug has no charge.
        .filter(|device| kind(device).is_some_and(|kind| kind > 1))
        .collect();
    found.sort_by_key(|device| kind(device) != Some(2));
    let own = found
        .iter()
        .filter(|device| kind(device) == Some(2))
        .count();
    let mut count = 0;
    found
        .into_iter()
        .filter_map(|device| {
            let name = match kind(device)? {
                2 => {
                    count += 1;
                    if own > 1 {
                        format!("Laptop battery {count}")
                    } else {
                        "Laptop battery".to_owned()
                    }
                }
                other => {
                    let model: String = number(device, "Model").unwrap_or_default();
                    match model.trim() {
                        "" => thing(other).to_owned(),
                        model => model.to_owned(),
                    }
                }
            };
            let percent = number::<f64>(device, "Percentage")?;
            Some(Device {
                name,
                icon: icon(kind(device)?),
                percent: percent.clamp(0.0, 100.0).round() as u8,
                state: state(device),
            })
        })
        .collect()
}

fn thing(kind: u32) -> &'static str {
    match kind {
        3 => "Backup power",
        5 => "Mouse",
        6 => "Keyboard",
        8 => "Phone",
        10 => "Tablet",
        12 => "Game controller",
        13 => "Pen",
        14 => "Touchpad",
        17 => "Headset",
        18 => "Speakers",
        19 => "Headphones",
        _ => "Device",
    }
}

fn icon(kind: u32) -> Icon {
    match kind {
        5 | 14 => Icon::Mouse,
        6 => Icon::Keyboard,
        17 | 19 => Icon::Headset,
        _ => Icon::Battery,
    }
}

fn state(device: &Properties) -> String {
    let time = |name, end: &str| {
        number::<i64>(device, name)
            .filter(|&seconds| seconds >= 60)
            .map(|seconds| format!(", {} {end}", duration(seconds)))
            .unwrap_or_default()
    };
    match number::<u32>(device, "State") {
        Some(1) => format!("Charging{}", time("TimeToFull", "until full")),
        Some(2) => format!("In use{}", time("TimeToEmpty", "left")),
        Some(3) => "Empty".to_owned(),
        Some(4) => "Full".to_owned(),
        Some(5 | 6) => "Plugged in, not charging".to_owned(),
        _ => String::new(),
    }
}

fn duration(seconds: i64) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    fn device(values: &[(&str, Value<'static>)]) -> Properties {
        values
            .iter()
            .map(|(name, value)| ((*name).to_owned(), value.try_to_owned().unwrap()))
            .collect()
    }

    #[test]
    fn the_laptop_comes_first_and_a_plug_is_left_out() {
        let mouse = device(&[
            ("Type", 5_u32.into()),
            ("Percentage", 40.4.into()),
            ("Model", "Example Mouse".into()),
        ]);
        let plug = device(&[("Type", 1_u32.into())]);
        let laptop = device(&[
            ("Type", 2_u32.into()),
            ("Percentage", 63.6.into()),
            ("State", 2_u32.into()),
            ("TimeToEmpty", 8100_i64.into()),
        ]);
        let found = batteries(&[mouse, plug, laptop]);
        let shown: Vec<_> = found
            .iter()
            .map(|d| (d.name.as_str(), d.percent, d.state.as_str()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Laptop battery", 64, "In use, 2 h 15 min left"),
                ("Example Mouse", 40, ""),
            ]
        );
    }
}
