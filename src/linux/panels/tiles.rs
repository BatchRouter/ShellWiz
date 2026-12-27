//! The switches of the quick panel, asked from the services of the system.
use super::{Kind, Read, State};
use crate::control::{self, Desktop, Properties};
use crate::panels::MODES;
use std::collections::HashMap;
use std::sync::atomic::{AtomicI32, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use zbus::blocking::Connection;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_ROOT: &str = "/org/freedesktop/NetworkManager";
const NM_STORE: &str = "/org/freedesktop/NetworkManager/Settings";
const NM_STORE_API: &str = "org.freedesktop.NetworkManager.Settings";
const NM_PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const NM_ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const NM_DEVICE: &str = "org.freedesktop.NetworkManager.Device";
/// NMDeviceWifiCapabilities: can be an access point.
const CAN_SHARE: u32 = 0x40;
const HOTSPOT_LIMIT: Duration = Duration::from_secs(30);
const ADAPTER: &str = "org.bluez.Adapter1";
const RFKILL: [(&str, &str); 2] = [
    (
        "org.cinnamon.SettingsDaemon.Rfkill",
        "/org/cinnamon/SettingsDaemon/Rfkill",
    ),
    (
        "org.gnome.SettingsDaemon.Rfkill",
        "/org/gnome/SettingsDaemon/Rfkill",
    ),
];
const UPOWER: &str = "org.freedesktop.UPower";
const BACKLIGHT: &str = "/org/freedesktop/UPower/KbdBacklight";
const BACKLIGHT_API: &str = "org.freedesktop.UPower.KbdBacklight";
const NIGHT: &str = "night-light-enabled";

/// Everything this computer can switch.
pub fn read() -> HashMap<Kind, Read> {
    let mut found = HashMap::new();
    let mut add = |kind, on| {
        found.insert(kind, Read::switch(kind, on));
    };
    let bus = control::system_bus().ok();
    let network = bus.as_ref().and_then(network);
    if let Some(network) = &network
        && let Some(card) = &network.card
    {
        add(Kind::Wifi, network.wifi);
        if card.can_share {
            add(Kind::Hotspot, hotspot_link(network).is_some());
        }
    }
    if let Some(on) = airplane(network.as_ref()) {
        add(Kind::Airplane, on);
    }
    if let Some(on) = bus.as_ref().and_then(bluetooth) {
        add(Kind::Bluetooth, on);
    }
    if crate::night_light::available() {
        if let Some(view) = crate::night_light::view() {
            add(Kind::NightLight, view.night.on);
        }
    } else if let Some(schema) = night_schema(control::desktop())
        && control::has_key(schema, NIGHT)
        && let Ok(value) = control::get(schema, NIGHT)
    {
        add(Kind::NightLight, value == "true");
    }
    if crate::notices::serving() {
        add(Kind::Quiet, crate::notices::quiet_choices().on);
    }
    if let Some((now, _)) = bus.as_ref().and_then(backlight) {
        add(Kind::KeyboardLight, now > 0);
    }
    if let Ok(mode) = crate::power::read_mode()
        && let Some(read) = power(&mode, crate::power::has_performance())
    {
        found.insert(Kind::Power, read);
    }
    found
}

pub fn set(kind: Kind, next: State) -> Result<(), String> {
    let failed = || format!("{} could not be changed.", kind.name());
    match kind {
        Kind::Wifi => ask(kind, |bus| {
            set_property(bus, NM, NM_ROOT, NM, "WirelessEnabled", next.on)
        }),
        Kind::Airplane => set_airplane(next.on),
        Kind::Bluetooth => set_bluetooth(next.on),
        Kind::NightLight if crate::night_light::available() => {
            switch_night(next.on).ok_or_else(failed)
        }
        Kind::NightLight => night_schema(control::desktop())
            .and_then(|schema| {
                control::set(schema, NIGHT, if next.on { "true" } else { "false" }).ok()
            })
            .ok_or_else(failed),
        Kind::Quiet => {
            crate::notices::change_quiet(|quiet| quiet.on = next.on);
            Ok(())
        }
        Kind::Power => profile_of(next.label)
            .ok_or_else(failed)
            .and_then(|profile| crate::power::write_mode(profile).map_err(|_| failed())),
        Kind::KeyboardLight => set_backlight(next.on),
        Kind::Hotspot => set_hotspot(next.on),
    }
}

fn switch_night(on: bool) -> Option<()> {
    let mut night = crate::night_light::view()?.night;
    (night.on, night.skip_until) = (on, 0);
    crate::night_light::set(night);
    Some(())
}

/// Why a change was not made, without the words of the service.
fn refusal(kind: Kind, error: &zbus::Error) -> String {
    if control::refused(error).contains("permission") {
        return "The system did not allow this.".into();
    }
    format!("{} could not be changed.", kind.name())
}

/// A change that may wait for a password.
fn ask(kind: Kind, work: impl FnOnce(&Connection) -> zbus::Result<()>) -> Result<(), String> {
    control::asking_bus()
        .and_then(|bus| work(&bus))
        .map_err(|error| refusal(kind, &error))
}

fn set_property(
    bus: &Connection,
    service: &str,
    path: &str,
    interface: &str,
    name: &str,
    value: bool,
) -> zbus::Result<()> {
    bus.call_method(
        Some(service),
        path,
        Some("org.freedesktop.DBus.Properties"),
        "Set",
        &(interface, name, Value::from(value)),
    )
    .map(drop)
}

fn get<T: TryFrom<OwnedValue>>(values: &Properties, name: &str) -> Option<T> {
    T::try_from(values.get(name)?.try_clone().ok()?).ok()
}

struct Card {
    can_share: bool,
}

struct Network {
    wifi: bool,
    wwan: Option<bool>,
    card: Option<Card>,
    active: Vec<OwnedObjectPath>,
}

fn network(bus: &Connection) -> Option<Network> {
    let manager = control::properties(bus, NM, NM_ROOT, NM).ok()?;
    let devices: Vec<OwnedObjectPath> = get(&manager, "Devices").unwrap_or_default();
    let card = devices.iter().find_map(|device| {
        let values = control::properties(bus, NM, device.as_str(), NM_DEVICE).ok()?;
        if get::<u32>(&values, "DeviceType") != Some(2) {
            return None;
        }
        let wireless = format!("{NM_DEVICE}.Wireless");
        let values = control::properties(bus, NM, device.as_str(), &wireless).ok()?;
        let can = get::<u32>(&values, "WirelessCapabilities").unwrap_or(0);
        Some(Card {
            can_share: can & CAN_SHARE != 0,
        })
    });
    Some(Network {
        wifi: get(&manager, "WirelessEnabled").unwrap_or(false),
        wwan: get(&manager, "WwanEnabled"),
        card,
        active: get(&manager, "ActiveConnections").unwrap_or_default(),
    })
}

type Settings = HashMap<String, HashMap<String, OwnedValue>>;

fn access_point(bus: &Connection, profile: &str) -> bool {
    bus.call_method(Some(NM), profile, Some(NM_PROFILE), "GetSettings", &())
        .and_then(|reply| reply.body().deserialize::<Settings>())
        .ok()
        .and_then(|settings| {
            let mode = settings.get("802-11-wireless")?.get("mode")?;
            mode.downcast_ref::<String>().ok()
        })
        .is_some_and(|mode| mode == "ap")
}

/// The running hotspot, if one is on.
fn hotspot_link(network: &Network) -> Option<OwnedObjectPath> {
    let bus = control::system_bus().ok()?;
    network.active.iter().find_map(|active| {
        let values = control::properties(&bus, NM, active.as_str(), NM_ACTIVE).ok()?;
        let profile: OwnedObjectPath = get(&values, "Connection")?;
        access_point(&bus, profile.as_str()).then(|| active.clone())
    })
}

fn set_hotspot(on: bool) -> Result<(), String> {
    let kind = Kind::Hotspot;
    let bus = control::asking_bus().map_err(|error| refusal(kind, &error))?;
    let failed = |error| refusal(kind, &error);
    if !on {
        let Some(active) = network(&bus).as_ref().and_then(hotspot_link) else {
            return Ok(());
        };
        return bus
            .call_method(Some(NM), NM_ROOT, Some(NM), "DeactivateConnection", &active)
            .map(drop)
            .map_err(failed);
    }
    let profiles: Vec<OwnedObjectPath> = bus
        .call_method(
            Some(NM),
            NM_STORE,
            Some(NM_STORE_API),
            "ListConnections",
            &(),
        )
        .and_then(|reply| reply.body().deserialize())
        .map_err(failed)?;
    let profile = profiles
        .into_iter()
        .find(|profile| access_point(&bus, profile.as_str()))
        .ok_or("Set up the hotspot in the settings first.")?;
    let none = ObjectPath::from_static_str_unchecked("/");
    let body = (&profile, &none, &none);
    let active: OwnedObjectPath = bus
        .call_method(Some(NM), NM_ROOT, Some(NM), "ActivateConnection", &body)
        .and_then(|reply| reply.body().deserialize())
        .map_err(failed)?;
    let deadline = Instant::now() + HOTSPOT_LIMIT;
    while Instant::now() < deadline {
        let state = control::properties(&bus, NM, active.as_str(), NM_ACTIVE)
            .ok()
            .and_then(|values| get::<u32>(&values, "State"));
        match state {
            Some(2) => return Ok(()),
            Some(0 | 1) => thread::sleep(Duration::from_millis(250)),
            _ => break,
        }
    }
    Err("The hotspot could not start.".into())
}

/// The desktop's switch for all radios, if it has one.
fn airplane_service() -> Option<(bool, &'static str, &'static str)> {
    let bus = control::session_bus().ok()?;
    RFKILL.iter().find_map(|&(service, path)| {
        let values = control::properties(&bus, service, path, service).ok()?;
        if get::<bool>(&values, "HasAirplaneMode") == Some(false) {
            return None;
        }
        Some((get(&values, "AirplaneMode")?, service, path))
    })
}

fn airplane(network: Option<&Network>) -> Option<bool> {
    if let Some((on, ..)) = airplane_service() {
        return Some(on);
    }
    let network = network.filter(|network| network.card.is_some())?;
    Some(!network.wifi && network.wwan != Some(true))
}

fn set_airplane(on: bool) -> Result<(), String> {
    let kind = Kind::Airplane;
    if let Some((_, service, path)) = airplane_service() {
        return control::session_bus()
            .and_then(|bus| set_property(&bus, service, path, service, "AirplaneMode", on))
            .map_err(|error| refusal(kind, &error));
    }
    ask(kind, |bus| {
        set_property(bus, NM, NM_ROOT, NM, "WirelessEnabled", !on)?;
        if control::properties(bus, NM, NM_ROOT, NM)?.contains_key("WwanEnabled") {
            set_property(bus, NM, NM_ROOT, NM, "WwanEnabled", !on)?;
        }
        Ok(())
    })
}

type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

/// The first adapter and whether it is on.
fn adapter(bus: &Connection) -> Option<(String, bool)> {
    let objects: Objects = bus
        .call_method(
            Some("org.bluez"),
            "/",
            Some("org.freedesktop.DBus.ObjectManager"),
            "GetManagedObjects",
            &(),
        )
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    objects
        .into_iter()
        .filter_map(|(path, interfaces)| {
            let on = get::<bool>(interfaces.get(ADAPTER)?, "Powered").unwrap_or(false);
            Some((path.as_str().to_owned(), on))
        })
        .min()
}

fn bluetooth(bus: &Connection) -> Option<bool> {
    adapter(bus).map(|(_, on)| on)
}

fn set_bluetooth(on: bool) -> Result<(), String> {
    let kind = Kind::Bluetooth;
    let bus = control::system_bus().map_err(|error| refusal(kind, &error))?;
    let (path, _) = adapter(&bus).ok_or("Bluetooth could not be changed.")?;
    ask(kind, |bus| {
        set_property(bus, "org.bluez", &path, ADAPTER, "Powered", on)
    })
}

fn night_schema(desktop: Desktop) -> Option<&'static str> {
    match desktop {
        Desktop::Cinnamon => Some("org.cinnamon.settings-daemon.plugins.color"),
        Desktop::Gnome => Some("org.gnome.settings-daemon.plugins.color"),
        Desktop::Kde | Desktop::Other => None,
    }
}

fn level(bus: &Connection, method: &str) -> Option<i32> {
    bus.call_method(Some(UPOWER), BACKLIGHT, Some(BACKLIGHT_API), method, &())
        .ok()?
        .body()
        .deserialize()
        .ok()
}

/// How bright the keyboard light is, and how bright it can be.
fn backlight(bus: &Connection) -> Option<(i32, i32)> {
    let most = level(bus, "GetMaxBrightness").filter(|&most| most > 0)?;
    Some((level(bus, "GetBrightness")?, most))
}

fn set_backlight(on: bool) -> Result<(), String> {
    /// The level it had when it was turned off.
    static LAST: AtomicI32 = AtomicI32::new(0);
    ask(Kind::KeyboardLight, |bus| {
        let (now, most) = backlight(bus).unwrap_or((0, 1));
        let wanted = if on {
            lit(LAST.load(Ordering::Relaxed), most)
        } else {
            LAST.store(now, Ordering::Relaxed);
            0
        };
        bus.call_method(
            Some(UPOWER),
            BACKLIGHT,
            Some(BACKLIGHT_API),
            "SetBrightness",
            &wanted,
        )
        .map(drop)
    })
}

fn lit(last: i32, most: i32) -> i32 {
    if last > 0 { last.min(most) } else { most }
}

fn profile_of(label: &str) -> Option<&'static str> {
    MODES
        .iter()
        .find(|(_, name)| *name == label)
        .map(|(profile, _)| *profile)
}

/// A press goes around: balanced, performance where there is one, power saver.
fn power(mode: &str, performance: bool) -> Option<Read> {
    let state = |profile: &str| {
        let (_, label) = MODES.iter().find(|(name, _)| *name == profile)?;
        Some(State {
            on: profile != "balanced",
            label,
        })
    };
    let next = match mode {
        "balanced" if performance => "performance",
        "balanced" => "power-saver",
        "performance" => "power-saver",
        _ => "balanced",
    };
    Some(Read {
        now: state(mode)?,
        next: state(next)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressing_the_power_tile_goes_through_the_modes() {
        let next = |mode, performance| profile_of(power(mode, performance).unwrap().next.label);
        assert_eq!(next("balanced", true), Some("performance"));
        assert_eq!(next("balanced", false), Some("power-saver"));
        assert_eq!(next("performance", true), Some("power-saver"));
        assert_eq!(next("power-saver", true), Some("balanced"));
        assert!(!power("balanced", true).unwrap().now.on);
        assert_eq!(power("", true), None);
    }

    #[test]
    fn the_keyboard_light_comes_back_as_bright_as_it_was() {
        assert_eq!(lit(0, 3), 3);
        assert_eq!(lit(1, 3), 1);
        assert_eq!(lit(9, 3), 3);
    }

    #[test]
    fn night_light_is_only_offered_where_the_desktop_has_it() {
        assert!(night_schema(Desktop::Cinnamon).is_some());
        assert_eq!(night_schema(Desktop::Kde), None);
    }
}
