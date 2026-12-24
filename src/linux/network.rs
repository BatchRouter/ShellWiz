//! Wired and Wi-Fi connections.
use std::net::Ipv4Addr;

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

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct InterfaceId(pub(super) u128);

pub(super) struct Wifi {
    pub id: InterfaceId,
    pub name: String,
    pub status: &'static str,
    pub networks: Result<Vec<Nearby>, WifiError>,
    pub scan_error: Option<WifiError>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct NetworkKey {
    ssid: Vec<u8>,
    /// D-Bus path of a saved connection, or empty.
    profile: String,
    secure: bool,
}

pub(super) struct Nearby {
    pub key: NetworkKey,
    pub name: String,
    pub connected: bool,
    pub signal: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WifiAction {
    Disconnect,
    Connect,
    WindowsSettings,
}

impl Nearby {
    pub fn action(&self) -> WifiAction {
        if self.connected {
            WifiAction::Disconnect
        } else if self.is_saved() {
            WifiAction::Connect
        } else {
            WifiAction::WindowsSettings
        }
    }
    pub fn security(&self) -> &'static str {
        if self.key.secure { "Secured" } else { "Open" }
    }
    pub fn is_saved(&self) -> bool {
        !self.key.profile.is_empty()
    }
    pub fn profile_label(&self) -> Option<String> {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WifiError {
    AccessDenied,
    RadioOff,
    ServiceUnavailable,
}

impl WifiError {
    pub fn message(self) -> String {
        match self {
            Self::AccessDenied => "NetworkManager did not allow this change.",
            Self::RadioOff => "Wi-Fi is turned off.",
            Self::ServiceUnavailable => "NetworkManager is not running.",
        }
        .into()
    }
}

pub(super) struct Snapshot {
    pub adapters: Result<Vec<Adapter>, u32>,
    pub wifi: Result<Vec<Wifi>, WifiError>,
}

/// Private screenshot fixtures must never enumerate or publish nearby networks.
pub(super) fn sample() -> Snapshot {
    let networks = [
        ("Studio", 96, true),
        ("Guest", 81, false),
        ("Library", 63, false),
    ]
    .into_iter()
    .map(|(name, signal, connected)| Nearby {
        name: name.into(),
        signal,
        connected,
        key: NetworkKey {
            ssid: name.into(),
            profile: if signal > 70 {
                name.into()
            } else {
                String::new()
            },
            secure: true,
        },
    })
    .collect();
    Snapshot {
        adapters: Ok(vec![Adapter {
            index: 1,
            name: "Wi-Fi".into(),
            kind: Kind::Wifi,
            connected: true,
            status: "Connected",
            addresses: vec![Ipv4Addr::new(192, 0, 2, 12)],
            gateways: vec![Ipv4Addr::new(192, 0, 2, 1)],
            receive_speed: 1_000_000_000,
            transmit_speed: 1_000_000_000,
        }]),
        wifi: Ok(vec![Wifi {
            id: InterfaceId(0),
            name: "Wi-Fi".into(),
            status: "Connected",
            networks: Ok(networks),
            scan_error: None,
        }]),
    }
}

pub(super) enum Request {
    Adapters,
    Read,
    Refresh,
    Connect(InterfaceId, NetworkKey),
    Disconnect(InterfaceId, NetworkKey),
}

impl Request {
    pub fn progress(&self) -> &'static str {
        match self {
            Self::Adapters | Self::Read => "Reading network status…",
            Self::Refresh => "Refreshing network status and nearby Wi-Fi…",
            Self::Connect(..) => "Connecting to Wi-Fi…",
            Self::Disconnect(..) => "Disconnecting from Wi-Fi…",
        }
    }
}

pub(super) struct Update {
    pub snapshot: Snapshot,
    pub message: Option<String>,
}

pub(super) fn run(_request: Request) -> Update {
    Update {
        snapshot: Snapshot {
            adapters: Ok(Vec::new()),
            wifi: Err(WifiError::ServiceUnavailable),
        },
        message: None,
    }
}

#[derive(Clone, Copy)]
pub(super) enum Page {
    Network,
    Wifi,
    Location,
}

pub(super) fn open_settings(_page: Page) -> bool {
    false
}
