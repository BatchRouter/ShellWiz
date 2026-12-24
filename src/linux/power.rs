//! Power mode, screen and sleep timers.
//! Timers belong to the desktop, the power mode to power-profiles-daemon.
use zbus::zvariant::{OwnedValue, Value};

use crate::control::{self, Desktop, Properties};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    PluggedIn,
    Battery,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Timeout {
    Screen,
    Sleep,
}

/// Linux has no power plans to keep track of.
pub(super) struct Plan {
    pub(super) name: Option<String>,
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

pub(super) fn has_timeout(source: Source, timeout: Timeout) -> bool {
    timer(control::desktop(), source, timeout)
        .is_some_and(|timer| control::has_key(timer.schema, timer.key))
}

impl Plan {
    pub(super) fn read() -> Result<Self, String> {
        Ok(Self { name: None })
    }

    pub(super) fn require_active(&self) -> Result<(), String> {
        Ok(())
    }

    pub(super) fn read_timeout(&self, source: Source, timeout: Timeout) -> Result<u32, String> {
        let timer = timer(control::desktop(), source, timeout)
            .ok_or("This desktop does not have this timer.")?;
        if let Some(action) = timer.action
            && control::get(timer.schema, action)? == "nothing"
        {
            return Ok(0);
        }
        seconds(&control::get(timer.schema, timer.key)?)
    }

    pub(super) fn set_timeout(
        &self,
        source: Source,
        timeout: Timeout,
        before: u32,
        after: u32,
    ) -> Result<(), String> {
        if self.read_timeout(source, timeout)? != before {
            return Err(
                "This setting changed while you were editing. Reload and try again.".into(),
            );
        }
        let timer = timer(control::desktop(), source, timeout)
            .ok_or("This desktop does not have this timer.")?;
        control::set(timer.schema, timer.key, &after.to_string())?;
        // A timer set to do nothing would otherwise stay off.
        if let Some(action) = timer.action
            && after != 0
            && control::get(timer.schema, action)? == "nothing"
        {
            control::set(timer.schema, action, "suspend")?;
        }
        Ok(())
    }
}

/// Zero and negative values both mean never.
fn seconds(value: &str) -> Result<u32, String> {
    value
        .parse::<i64>()
        .map(|seconds| u32::try_from(seconds.max(0)).unwrap_or(u32::MAX))
        .map_err(|_| "The desktop returned an unexpected timer value.".into())
}

pub(super) fn has_battery() -> bool {
    control::battery().is_some()
}

/// The shared modes, in their order.
const PROFILES: [&str; 3] = ["power-saver", "balanced", "performance"];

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

/// One mode covers the whole computer, so it is shown once.
pub(super) fn has_mode(source: Source) -> bool {
    source == Source::PluggedIn && daemon().is_ok()
}

pub(super) fn has_performance() -> bool {
    daemon().is_ok_and(|daemon| daemon.offered.iter().any(|name| name == PROFILES[2]))
}

fn mode_index(profile: &str) -> u32 {
    PROFILES
        .iter()
        .position(|name| *name == profile)
        .unwrap_or(PROFILES.len()) as u32
}

pub(super) fn read_mode(_source: Source) -> Result<u32, String> {
    Ok(mode_index(&daemon()?.active))
}

pub(super) fn write_mode(_source: Source, value: u32) -> Result<(), String> {
    let daemon = daemon()?;
    let profile = *PROFILES
        .get(value as usize)
        .filter(|profile| daemon.offered.iter().any(|name| name == **profile))
        .ok_or("This computer does not offer that power mode.")?;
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
    fn timer_values_and_modes_map_to_the_shared_ones() {
        assert_eq!(seconds("900"), Ok(900));
        assert_eq!(seconds("-1"), Ok(0));
        assert!(seconds("soon").is_err());
        assert_eq!(mode_index("power-saver"), 0);
        assert_eq!(mode_index("performance"), 2);
        assert_eq!(mode_index("something-new"), 3);
    }
}
