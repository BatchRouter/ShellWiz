//! Running systemd services, of the system and of this user.
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

use super::Service;
use crate::control;

const SYSTEMD: &str = "org.freedesktop.systemd1";
/// Process IDs take one call each, so they stop being asked for after this long.
const PID_LIMIT: Duration = Duration::from_secs(3);

/// Name, description, load, active and sub state, followed unit, object path and job.
type Unit = (
    String,
    String,
    String,
    String,
    String,
    String,
    OwnedObjectPath,
    u32,
    String,
    OwnedObjectPath,
);

fn list(bus: &Connection) -> zbus::Result<Vec<Unit>> {
    let states = ["active", "reloading", "activating", "deactivating"];
    bus.call_method(
        Some(SYSTEMD),
        "/org/freedesktop/systemd1",
        Some("org.freedesktop.systemd1.Manager"),
        "ListUnitsByPatterns",
        &(states.as_slice(), ["*.service"].as_slice()),
    )?
    .body()
    .deserialize()
}

/// The shared state name, or `None` for a unit with no running process,
/// such as a one-off task that stays "active" after it exits.
fn state(active: &str, sub: &str) -> Option<&'static str> {
    match (active, sub) {
        ("active", "running") => Some("Running"),
        ("reloading", _) => Some("Reloading"),
        ("activating", _) => Some("Starting"),
        ("deactivating", _) => Some("Stopping"),
        _ => None,
    }
}

fn main_process(bus: &Connection, unit: &OwnedObjectPath) -> Option<u32> {
    let value: OwnedValue = bus
        .call_method(
            Some(SYSTEMD),
            unit,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &("org.freedesktop.systemd1.Service", "MainPID"),
        )
        .ok()?
        .body()
        .deserialize()
        .ok()?;
    value.downcast_ref::<u32>().ok().filter(|&pid| pid != 0)
}

fn rows(bus: &Connection, user: bool, started: Instant) -> zbus::Result<Vec<Service>> {
    Ok(list(bus)?
        .into_iter()
        .filter_map(|(name, description, _, active, sub, _, path, ..)| {
            let state = state(&active, &sub)?;
            let pid = (started.elapsed() < PID_LIMIT)
                .then(|| main_process(bus, &path))
                .flatten();
            Some(service(name, description, user, state, pid))
        })
        .collect())
}

/// The two managers can run a unit of the same name, so the user's is marked.
fn service(
    name: String,
    description: String,
    user: bool,
    state: &'static str,
    pid: Option<u32>,
) -> Service {
    let display_name = if description.is_empty() {
        name.clone()
    } else {
        description
    };
    Service {
        name: if user { format!("{name} (user)") } else { name },
        display_name,
        state,
        pid,
    }
}

pub(super) fn active_services() -> io::Result<Vec<Service>> {
    // The directory systemd creates when it runs the system.
    if !Path::new("/run/systemd/system").is_dir() {
        return Err(io::Error::other(
            "This system does not use systemd, so ShellWiz cannot list its services.",
        ));
    }
    let started = Instant::now();
    let mut services = control::system_bus()
        .and_then(|bus| rows(&bus, false, started))
        .map_err(|error| io::Error::other(format!("systemd did not answer. {error}")))?;
    // A session without a user manager still has the system list.
    if let Ok(user) = control::session_bus().and_then(|bus| rows(&bus, true, started)) {
        services.extend(user);
    }
    services
        .sort_by_cached_key(|service| (service.display_name.to_lowercase(), service.name.clone()));
    Ok(services)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_units_with_a_process_count_as_running() {
        assert_eq!(state("active", "running"), Some("Running"));
        assert_eq!(state("active", "exited"), None);
        assert_eq!(state("activating", "auto-restart"), Some("Starting"));
        assert_eq!(state("inactive", "dead"), None);
    }

    #[test]
    fn user_units_are_marked_and_blank_descriptions_fall_back_to_the_name() {
        let row = service("dbus.service".into(), String::new(), true, "Running", None);
        assert_eq!(row.name, "dbus.service (user)");
        assert_eq!(row.display_name, "dbus.service");
    }
}
