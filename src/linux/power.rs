//! Power mode, screen and sleep timers.
//! Timers belong to the desktop, the power mode to power-profiles-daemon.
use zbus::zvariant::{OwnedValue, Value};

use crate::control::{self, Desktop, Properties};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    PluggedIn,
    Battery,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Timeout {
    Screen,
    Sleep,
}

/// Where a desktop keeps one timer, in seconds.
struct Timer {
    schema: &'static str,
    key: &'static str,
    /// What happens when the time is up. `nothing` turns the timer off.
    action: Option<&'static str>,
}

fn timer(desktop: Desktop, source: Source, timeout: Timeout) -> Option<Timer> {
    const CINNAMON: &str = "org.cinnamon.settings-daemon.plugins.power";
    const GNOME: &str = "org.gnome.settings-daemon.plugins.power";
    let battery = source == Source::Battery;
    let sleep = |schema| Timer {
        schema,
        key: if battery {
            "sleep-inactive-battery-timeout"
        } else {
            "sleep-inactive-ac-timeout"
        },
        action: Some(if battery {
            "sleep-inactive-battery-type"
        } else {
            "sleep-inactive-ac-type"
        }),
    };
    match (desktop, timeout) {
        (Desktop::Cinnamon, Timeout::Screen) => Some(Timer {
            schema: CINNAMON,
            key: if battery {
                "sleep-display-battery"
            } else {
                "sleep-display-ac"
            },
            action: None,
        }),
        (Desktop::Cinnamon, Timeout::Sleep) => Some(sleep(CINNAMON)),
        // GNOME blanks the screen after the same time on either power source.
        (Desktop::Gnome, Timeout::Screen) => (!battery).then_some(Timer {
            schema: "org.gnome.desktop.session",
            key: "idle-delay",
            action: None,
        }),
        (Desktop::Gnome, Timeout::Sleep) => Some(sleep(GNOME)),
        _ => None,
    }
}

/// Seconds until it happens. Zero is never.
pub fn read_timer(source: Source, timeout: Timeout) -> Result<u32, String> {
    let timer = timer(control::desktop(), source, timeout)
        .ok_or("This desktop does not have this timer.")?;
    if let Some(action) = timer.action
        && control::get(timer.schema, action)? == "nothing"
    {
        return Ok(0);
    }
    seconds(&control::get(timer.schema, timer.key)?)
}

pub fn set_timer(source: Source, timeout: Timeout, seconds: u32) -> Result<(), String> {
    let timer = timer(control::desktop(), source, timeout)
        .ok_or("This desktop does not have this timer.")?;
    control::set(timer.schema, timer.key, &seconds.to_string())?;
    // A timer set to do nothing would otherwise stay off.
    if let Some(action) = timer.action
        && seconds != 0
        && control::get(timer.schema, action)? == "nothing"
    {
        control::set(timer.schema, action, "suspend")?;
    }
    Ok(())
}

/// Zero and negative values both mean never.
fn seconds(value: &str) -> Result<u32, String> {
    value
        .parse::<i64>()
        .map(|seconds| u32::try_from(seconds.max(0)).unwrap_or(u32::MAX))
        .map_err(|_| "The desktop returned an unexpected timer value.".into())
}

/// The daemon's names, newest first.
const DAEMONS: [(&str, &str); 2] = [
    (
        "org.freedesktop.UPower.PowerProfiles",
        "/org/freedesktop/UPower/PowerProfiles",
    ),
    ("net.hadess.PowerProfiles", "/net/hadess/PowerProfiles"),
];

struct Daemon {
    service: &'static str,
    path: &'static str,
    active: String,
    offered: Vec<String>,
}

fn daemon() -> Result<Daemon, String> {
    let bus = control::system_bus().map_err(|error| format!("No system bus. {error}"))?;
    DAEMONS
        .into_iter()
        .find_map(|(service, path)| {
            let found = control::properties(&bus, service, path, service).ok()?;
            Some(Daemon {
                service,
                path,
                active: active_profile(&found),
                offered: offered_profiles(&found),
            })
        })
        .ok_or_else(|| "Power modes need power-profiles-daemon, which did not answer.".into())
}

fn active_profile(properties: &Properties) -> String {
    properties
        .get("ActiveProfile")
        .and_then(|value| value.downcast_ref::<&str>().ok())
        .unwrap_or_default()
        .to_owned()
}

fn offered_profiles(properties: &Properties) -> Vec<String> {
    type Profile = std::collections::HashMap<String, OwnedValue>;
    properties
        .get("Profiles")
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| Vec::<Profile>::try_from(value).ok())
        .unwrap_or_default()
        .iter()
        .filter_map(|profile| profile.get("Profile")?.downcast_ref::<&str>().ok())
        .map(str::to_owned)
        .collect()
}

pub fn has_performance() -> bool {
    offers("performance")
}

fn offers(profile: &str) -> bool {
    daemon().is_ok_and(|daemon| daemon.offered.iter().any(|name| name == profile))
}

pub fn read_mode() -> Result<String, String> {
    Ok(daemon()?.active)
}

pub fn write_mode(profile: &str) -> Result<(), String> {
    let daemon = daemon()?;
    if !offers(profile) {
        return Err("This computer does not offer that power mode.".into());
    }
    control::system_bus()
        .and_then(|bus| {
            bus.call_method(
                Some(daemon.service),
                daemon.path,
                Some("org.freedesktop.DBus.Properties"),
                "Set",
                &(daemon.service, "ActiveProfile", Value::from(profile)),
            )
        })
        .map(drop)
        .map_err(|error| format!("The power mode was not changed. {error}"))
}

/// Whether the system can do something, by the name of its question, such as
/// `CanHibernate`.
pub fn allows(question: &str) -> bool {
    const LOGIN: &str = "org.freedesktop.login1";
    control::system_bus()
        .and_then(|bus| {
            bus.call_method(
                Some(LOGIN),
                "/org/freedesktop/login1",
                Some("org.freedesktop.login1.Manager"),
                question,
                &(),
            )?
            .body()
            .deserialize::<String>()
        })
        .is_ok_and(|answer| matches!(answer.as_str(), "yes" | "challenge"))
}

/// Whether this is a computer that closes.
pub fn lid() -> bool {
    const POWER: &str = "org.freedesktop.UPower";
    control::system_bus()
        .and_then(|bus| control::properties(&bus, POWER, "/org/freedesktop/UPower", POWER))
        .is_ok_and(|found| {
            found
                .get("LidIsPresent")
                .is_some_and(|lid| lid.downcast_ref::<bool>().unwrap_or(false))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_desktop_keeps_its_timers_in_its_own_place() {
        let key = |desktop, source, timeout| timer(desktop, source, timeout).map(|t| t.key);
        assert_eq!(
            key(Desktop::Cinnamon, Source::Battery, Timeout::Screen),
            Some("sleep-display-battery")
        );
        assert_eq!(
            key(Desktop::Gnome, Source::PluggedIn, Timeout::Screen),
            Some("idle-delay")
        );
        assert_eq!(key(Desktop::Gnome, Source::Battery, Timeout::Screen), None);
        assert_eq!(
            key(Desktop::Gnome, Source::Battery, Timeout::Sleep),
            Some("sleep-inactive-battery-timeout")
        );
        assert_eq!(key(Desktop::Other, Source::PluggedIn, Timeout::Sleep), None);
    }

    #[test]
    fn timers_below_zero_mean_never() {
        assert_eq!(seconds("900"), Ok(900));
        assert_eq!(seconds("-1"), Ok(0));
        assert!(seconds("soon").is_err());
    }
}
