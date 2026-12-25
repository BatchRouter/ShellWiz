//! The Thunderbolt service of the system, bolt.
use super::super::hardware::{bus, native as hardware};
use super::{Answer, Dock, Docks};
use crate::control::{self, Properties};
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, Value};

const SERVICE: &str = "org.freedesktop.bolt";
const ROOT: &str = "/org/freedesktop/bolt";
const MANAGER: &str = "org.freedesktop.bolt1.Manager";
const DEVICE: &str = "org.freedesktop.bolt1.Device";

static CHANGES: bus::Changes = bus::Changes::new();

pub fn watch() {
    CHANGES.watch(SERVICE);
}

pub fn changes() -> u64 {
    CHANGES.count()
}

/// The service alone says nothing, because it is installed on every computer.
pub fn present() -> bool {
    let port = hardware::entries(&hardware::at("sys/bus/thunderbolt/devices"))
        .iter()
        .any(|(name, _)| name.starts_with("domain"));
    port && bus::offered(SERVICE)
}

fn properties(bus: &Connection, path: &str, interface: &str) -> zbus::Result<Properties> {
    control::properties(bus, SERVICE, path, interface)
}

fn all() -> zbus::Result<Docks> {
    let bus = control::system_bus()?;
    let manager = properties(&bus, ROOT, MANAGER)?;
    let paths: Vec<OwnedObjectPath> = bus
        .call_method(Some(SERVICE), ROOT, Some(MANAGER), "ListDevices", &())?
        .body()
        .deserialize()?;
    let mut devices = Vec::new();
    for path in paths {
        let Ok(values) = properties(&bus, &path, DEVICE) else {
            continue;
        };
        // The port of the computer itself is not a device to allow.
        if bus::text(&values, "Type") == "host" {
            continue;
        }
        let label = bus::text(&values, "Label");
        let name = if label.is_empty() {
            format!(
                "{} {}",
                bus::text(&values, "Vendor"),
                bus::text(&values, "Name")
            )
        } else {
            label
        };
        devices.push(Dock {
            path: path.to_string(),
            uid: bus::text(&values, "Uid"),
            name: name.trim().to_owned(),
            status: bus::text(&values, "Status"),
            stored: bus::value(&values, "Stored").unwrap_or(false),
            policy: bus::text(&values, "Policy"),
        });
    }
    devices.sort_by_key(|dock| dock.name.to_lowercase());
    Ok(Docks {
        level: bus::text(&manager, "SecurityLevel"),
        devices,
    })
}

pub fn read() -> Result<Docks, String> {
    all().map_err(|_| "The devices cannot be read on this computer.".to_owned())
}

fn send(dock: &Dock, answer: Answer) -> zbus::Result<()> {
    let bus = control::asking_bus()?;
    let service = Some(SERVICE);
    match answer {
        Answer::Once => {
            bus.call_method(
                service,
                dock.path.as_str(),
                Some(DEVICE),
                "Authorize",
                &("",),
            )?;
        }
        Answer::Always if dock.stored => {
            bus.call_method(
                service,
                dock.path.as_str(),
                Some("org.freedesktop.DBus.Properties"),
                "Set",
                &(DEVICE, "Policy", Value::from("auto")),
            )?;
            // Remembering it alone does not switch it on now.
            if dock.status == "connected" {
                bus.call_method(
                    service,
                    dock.path.as_str(),
                    Some(DEVICE),
                    "Authorize",
                    &("",),
                )?;
            }
        }
        Answer::Always => {
            let what = (dock.uid.as_str(), "auto", "");
            bus.call_method(service, ROOT, Some(MANAGER), "EnrollDevice", &what)?;
        }
        Answer::Never => {
            let what = (dock.uid.as_str(),);
            bus.call_method(service, ROOT, Some(MANAGER), "ForgetDevice", &what)?;
        }
    }
    Ok(())
}

pub fn answer(dock: &Dock, answer: Answer) -> Result<(), String> {
    send(dock, answer).map_err(|_| "The system did not do that for this device.".to_owned())
}
