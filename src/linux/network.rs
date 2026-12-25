//! Wired and Wi-Fi connections through NetworkManager on the system bus.
use std::cell::RefCell;
use std::collections::HashMap;
use std::net::Ipv4Addr;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Ui};
use wiz_ui::{Button, icons::Icon};
use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Value};

#[path = "network/nm.rs"]
mod nm;
#[path = "network/password.rs"]
mod password;
#[path = "network/wifi.rs"]
mod wifi;
use nm::*;
pub(super) use password::{PasswordField, Secret};
use wifi::*;

#[cfg(test)]
use password::*;
pub(super) use wifi::{Nearby, NetworkKey, Snapshot, Wifi, WifiAction, WifiError, sample};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";

// Writes can wait for the person to answer a polkit prompt.
const CALL_LIMIT: Duration = Duration::from_secs(30);
const SCAN_LIMIT: Duration = Duration::from_secs(10);
const CONNECT_LIMIT: Duration = Duration::from_secs(30);
const DISCONNECT_LIMIT: Duration = Duration::from_secs(12);
const POLL: Duration = Duration::from_millis(250);

// NMDeviceState
const UNAVAILABLE: u32 = 20;
const DISCONNECTED: u32 = 30;
const NEED_AUTH: u32 = 60;
const IP_CONFIG: u32 = 70;
const ACTIVATED: u32 = 100;

type Props = HashMap<String, OwnedValue>;
type Settings = HashMap<String, Props>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Kind {
    Ethernet,
    Wifi,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ethernet => "Ethernet",
            Self::Wifi => "Wi-Fi",
        }
    }
}

pub(super) struct Adapter {
    pub index: u32,
    pub name: String,
    pub kind: Kind,
    pub connected: bool,
    pub status: &'static str,
    pub addresses: Vec<Ipv4Addr>,
    pub gateways: Vec<Ipv4Addr>,
    pub receive_speed: u64,
    pub transmit_speed: u64,
}

/// The number at the end of the device's object path.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct InterfaceId(pub(super) u128);

impl InterfaceId {
    fn of(path: &str) -> Self {
        Self(
            path.rsplit('/')
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(0),
        )
    }
    fn path(self) -> String {
        format!("{ROOT}/Devices/{}", self.0)
    }
}

pub(super) enum Request {
    Adapters,
    Read,
    Refresh,
    Connect(InterfaceId, NetworkKey),
    Join(InterfaceId, NetworkKey, Secret),
    Disconnect(InterfaceId, NetworkKey),
}

impl Request {
    pub fn progress(&self) -> &'static str {
        match self {
            Self::Adapters | Self::Read => "Reading network status…",
            Self::Refresh => "Refreshing network status and nearby Wi-Fi…",
            Self::Connect(..) | Self::Join(..) => "Connecting to Wi-Fi…",
            Self::Disconnect(..) => "Disconnecting from Wi-Fi…",
        }
    }
}

pub(super) struct Update {
    pub snapshot: Snapshot,
    pub message: Option<String>,
}

pub(super) fn run(request: Request) -> Update {
    // zbus honours DBUS_SYSTEM_BUS_ADDRESS, which private test buses use.
    let bus = Builder::system().and_then(|bus| bus.method_timeout(CALL_LIMIT).build());
    match bus {
        Ok(bus) => Nm(bus).run(request),
        Err(_) => Update {
            snapshot: Snapshot {
                adapters: Err(0),
                wifi: Err(WifiError::ServiceUnavailable),
            },
            message: None,
        },
    }
}

fn get<T: TryFrom<OwnedValue>>(props: &Props, name: &str) -> Option<T> {
    props.get(name)?.try_clone().ok()?.try_into().ok()
}

fn number(props: &Props, name: &str) -> u32 {
    get(props, name).unwrap_or(0)
}

/// NetworkManager uses "/" for no object.
fn object(props: &Props, name: &str) -> Option<String> {
    get::<OwnedObjectPath>(props, name)
        .map(|path| path.as_str().to_owned())
        .filter(|path| path != "/")
}

fn objects(props: &Props, name: &str) -> Vec<String> {
    get::<Vec<OwnedObjectPath>>(props, name)
        .unwrap_or_default()
        .iter()
        .map(|path| path.as_str().to_owned())
        .collect()
}

/// Names are byte strings and may contain invalid UTF-8 or control codes.
fn label(ssid: &[u8]) -> String {
    String::from_utf8_lossy(ssid)
        .chars()
        .map(|ch| if ch.is_control() { '\u{fffd}' } else { ch })
        .collect()
}

fn status(state: u32, kind: Kind) -> &'static str {
    match state {
        10 => "Not managed",
        UNAVAILABLE if kind == Kind::Ethernet => "Cable unplugged",
        UNAVAILABLE => "Unavailable",
        DISCONNECTED => "Disconnected",
        40..=90 => "Connecting",
        ACTIVATED => "Connected",
        110 => "Disconnecting",
        120 => "Connection failed",
        _ => "Status unknown",
    }
}

#[derive(Clone, Copy)]
pub(super) enum Page {
    Network,
    Wifi,
    Location,
}

/// Our own network page, in the settings window.
pub(super) fn open_settings(_page: Page) -> bool {
    let Ok(mut child) = std::env::current_exe().and_then(|program| {
        Command::new(program)
            .args(["--settings", "network"])
            .spawn()
    }) else {
        return false;
    };
    // Collect the exit status so no dead process is left behind.
    thread::spawn(move || child.wait());
    true
}

#[cfg(test)]
#[path = "network_mock.rs"]
mod mock;

#[cfg(test)]
#[path = "network/tests.rs"]
mod tests;
