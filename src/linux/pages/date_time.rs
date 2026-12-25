//! The clock service of systemd, `timedated`.
use crate::control;
use shellwiz::LocalTime;
use zbus::blocking::{Connection, Proxy};

const SERVICE: &str = "org.freedesktop.timedate1";
const PATH: &str = "/org/freedesktop/timedate1";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub zone: String,
    pub automatic: bool,
    pub can_sync: bool,
    pub synchronized: bool,
}

pub fn read() -> Result<Status, String> {
    let read = || {
        let bus = control::system_bus()?;
        control::properties(&bus, SERVICE, PATH, SERVICE)
    };
    let values = read().map_err(|_| "This system has no clock service to change.".to_owned())?;
    let yes = |name: &str| {
        values
            .get(name)
            .and_then(|value| value.downcast_ref::<bool>().ok())
            .unwrap_or(false)
    };
    Ok(Status {
        zone: values
            .get("Timezone")
            .and_then(|value| value.downcast_ref::<String>().ok())
            .unwrap_or_default(),
        automatic: yes("NTP"),
        can_sync: yes("CanNTP"),
        synchronized: yes("NTPSynchronized"),
    })
}

pub fn zones() -> Vec<String> {
    control::system_bus()
        .and_then(|bus| proxy(&bus)?.call("ListTimezones", &()))
        .unwrap_or_default()
}

fn proxy(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, SERVICE, PATH, SERVICE)
}

/// The last argument of each call lets the system ask for a password.
fn change(call: impl FnOnce(&Proxy<'static>) -> zbus::Result<()>) -> Result<(), String> {
    control::asking_bus()
        .and_then(|bus| call(&proxy(&bus)?))
        .map_err(|error| control::refused(&error))
}

pub fn use_12_hours(on: bool) {
    let (cinnamon, others) = if on {
        ("false", "'12h'")
    } else {
        ("true", "'24h'")
    };
    // A desktop without one of these has nothing to follow.
    let _ = control::set("org.cinnamon.desktop.interface", "clock-use-24h", cinnamon);
    let _ = control::set("org.gnome.desktop.interface", "clock-format", others);
}

pub fn set_automatic(on: bool) -> Result<(), String> {
    change(|clock| clock.call("SetNTP", &(on, true)))
}

pub fn set_zone(zone: &str) -> Result<(), String> {
    change(|clock| clock.call("SetTimezone", &(zone, true)))?;
    shellwiz::native::reload_time_zone();
    Ok(())
}

pub fn set_time(time: LocalTime) -> Result<(), String> {
    let seconds = shellwiz::native::seconds(time).ok_or("This time does not exist.")?;
    change(|clock| clock.call("SetTime", &(seconds * 1_000_000, false, true)))
}
