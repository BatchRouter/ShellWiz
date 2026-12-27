//! Wi-Fi networks: what they ask for and the list that is shown.

use super::*;

pub(crate) struct Wifi {
    pub id: InterfaceId,
    pub name: String,
    pub status: &'static str,
    pub networks: Result<Vec<Nearby>, WifiError>,
    pub scan_error: Option<WifiError>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Security {
    Open,
    /// Encrypted without a password (OWE).
    Enhanced,
    Wep,
    /// WPA2 or WPA3 with a shared password.
    Personal,
    Enterprise,
}

/// What one access point, or one saved profile, asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Requires {
    pub(super) security: Security,
    pub(super) psk: bool,
    pub(super) sae: bool,
}

impl Requires {
    fn only(security: Security) -> Self {
        Self {
            security,
            psk: false,
            sae: false,
        }
    }

    /// From the NM80211ApFlags and NM80211ApSecurityFlags of an access point.
    pub(super) fn from_flags(flags: u32, wpa: u32, rsn: u32) -> Self {
        let keys = wpa | rsn;
        let (psk, sae) = (keys & 0x100 != 0, keys & 0x400 != 0);
        if keys & (0x200 | 0x2000) != 0 {
            Self::only(Security::Enterprise)
        } else if psk || sae {
            Self {
                security: Security::Personal,
                psk,
                sae,
            }
        } else if keys & 0x800 != 0 {
            Self::only(Security::Enhanced)
        } else if flags & 1 != 0 && keys & 0x1000 == 0 {
            Self::only(Security::Wep)
        } else {
            Self::only(Security::Open)
        }
    }

    /// From a saved profile's 802-11-wireless-security key-mgmt.
    pub(super) fn from_key_mgmt(key_mgmt: Option<&str>) -> Self {
        match key_mgmt {
            None => Self::only(Security::Open),
            Some("owe") => Self::only(Security::Enhanced),
            Some("none" | "ieee8021x") => Self::only(Security::Wep),
            Some(name @ ("wpa-psk" | "sae")) => Self {
                security: Security::Personal,
                psk: name == "wpa-psk",
                sae: name == "sae",
            },
            Some(_) => Self::only(Security::Enterprise),
        }
    }

    fn accepts(self, profile: Self) -> bool {
        self.security == profile.security
            && (self.security != Security::Personal
                || (self.psk && profile.psk)
                || (self.sae && profile.sae))
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct NetworkKey {
    pub(super) ssid: Vec<u8>,
    pub(super) security: Security,
    /// D-Bus path of a saved connection, or empty.
    pub(super) profile: String,
}

pub(crate) struct Nearby {
    pub key: NetworkKey,
    pub name: String,
    pub connected: bool,
    pub signal: u32,
    pub(super) requires: Requires,
    profile_name: String,
    pub(super) access_point: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WifiAction {
    Disconnect,
    Connect,
    /// A new network that needs its password.
    Password,
    WindowsSettings,
}

impl Nearby {
    pub fn action(&self) -> WifiAction {
        if self.connected {
            return WifiAction::Disconnect;
        }
        match self.key.security {
            _ if self.is_saved() => WifiAction::Connect,
            Security::Open | Security::Enhanced => WifiAction::Connect,
            Security::Personal => WifiAction::Password,
            Security::Wep | Security::Enterprise => WifiAction::WindowsSettings,
        }
    }
    pub fn security(&self) -> &'static str {
        match self.key.security {
            Security::Open => "Open",
            Security::Enhanced | Security::Personal => "Secured",
            Security::Wep => "WEP",
            Security::Enterprise => "Enterprise",
        }
    }
    /// The name of a new network that asks for a company sign-in.
    pub fn company_ssid(&self) -> Option<&[u8]> {
        (self.action() == WifiAction::WindowsSettings && self.key.security == Security::Enterprise)
            .then_some(self.key.ssid.as_slice())
    }
    pub fn is_saved(&self) -> bool {
        !self.key.profile.is_empty()
    }
    pub fn profile_label(&self) -> Option<String> {
        (!self.profile_name.is_empty() && self.profile_name != self.name)
            .then(|| self.profile_name.clone())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WifiError {
    AccessDenied,
    RadioOff,
    ServiceUnavailable,
    Failed,
}

impl WifiError {
    pub fn message(self) -> String {
        match self {
            Self::AccessDenied => "You do not have permission to change the network.",
            Self::RadioOff => "Wi-Fi is turned off.",
            Self::ServiceUnavailable => "NetworkManager is not running.",
            Self::Failed => "NetworkManager could not read or change Wi-Fi.",
        }
        .into()
    }

    /// From a D-Bus error name.
    pub(super) fn named(name: &str) -> Self {
        if name.ends_with(".ServiceUnknown") || name.ends_with(".NameHasNoOwner") {
            Self::ServiceUnavailable
        } else if [".NotAuthorized", ".PermissionDenied", ".AccessDenied"]
            .iter()
            .any(|end| name.ends_with(end))
        {
            Self::AccessDenied
        } else {
            Self::Failed
        }
    }
}

impl From<zbus::Error> for WifiError {
    fn from(error: zbus::Error) -> Self {
        match error {
            zbus::Error::MethodError(name, ..) => Self::named(&name),
            zbus::Error::FDO(error) => match *error {
                zbus::fdo::Error::ServiceUnknown(_) => Self::ServiceUnavailable,
                zbus::fdo::Error::AccessDenied(_) => Self::AccessDenied,
                _ => Self::Failed,
            },
            _ => Self::Failed,
        }
    }
}

pub(crate) struct Snapshot {
    pub adapters: Result<Vec<Adapter>, u32>,
    pub wifi: Result<Vec<Wifi>, WifiError>,
}

/// Private screenshot fixtures must never enumerate or publish nearby networks.
pub(crate) fn sample() -> Snapshot {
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
        requires: Requires::from_key_mgmt(Some("wpa-psk")),
        profile_name: String::new(),
        access_point: String::new(),
        key: NetworkKey {
            ssid: name.into(),
            security: Security::Personal,
            profile: if signal > 70 {
                name.into()
            } else {
                String::new()
            },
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

pub(super) struct AccessPoint {
    pub(super) path: String,
    pub(super) ssid: Vec<u8>,
    pub(super) signal: u32,
    pub(super) requires: Requires,
}

pub(super) struct Profile {
    pub(super) path: String,
    pub(super) name: String,
    pub(super) ssid: Vec<u8>,
    pub(super) requires: Requires,
    /// The only interface this profile may use.
    pub(super) interface: Option<String>,
    pub(super) used: u64,
}

pub(super) fn profile(path: String, settings: &Settings) -> Option<Profile> {
    let connection = settings.get("connection")?;
    let wireless = settings.get("802-11-wireless")?;
    // A hotspot this computer shares is not a network to join.
    if get::<String>(wireless, "mode").is_some_and(|mode| mode != "infrastructure") {
        return None;
    }
    let key_mgmt = settings
        .get("802-11-wireless-security")
        .and_then(|security| get::<String>(security, "key-mgmt"));
    Some(Profile {
        path,
        name: get(connection, "id").unwrap_or_default(),
        ssid: get(wireless, "ssid")?,
        requires: Requires::from_key_mgmt(key_mgmt.as_deref()),
        interface: get(connection, "interface-name"),
        used: get(connection, "timestamp").unwrap_or(0),
    })
}

/// One row per name and security: connected first, then the strongest.
/// Hidden networks have no name to show and are left out.
pub(super) fn merge(
    points: Vec<AccessPoint>,
    active_point: Option<&str>,
    active_profile: Option<&str>,
    profiles: &[Profile],
    interface: &str,
) -> Vec<Nearby> {
    let mut rows: Vec<Nearby> = Vec::new();
    for point in points {
        if point.ssid.iter().all(|&byte| byte == 0) {
            continue;
        }
        let connected = active_point == Some(point.path.as_str());
        let found = rows.iter().position(|row| {
            row.key.ssid == point.ssid && row.key.security == point.requires.security
        });
        let row = match found {
            Some(index) => &mut rows[index],
            None => {
                rows.push(Nearby {
                    name: label(&point.ssid),
                    connected: false,
                    signal: 0,
                    requires: Requires::only(point.requires.security),
                    profile_name: String::new(),
                    access_point: point.path.clone(),
                    key: NetworkKey {
                        ssid: point.ssid,
                        security: point.requires.security,
                        profile: String::new(),
                    },
                });
                rows.last_mut().expect("just pushed")
            }
        };
        row.connected |= connected;
        row.requires.psk |= point.requires.psk;
        row.requires.sae |= point.requires.sae;
        if point.signal > row.signal {
            row.signal = point.signal;
            row.access_point = point.path;
        }
    }
    for row in &mut rows {
        let saved = profiles
            .iter()
            .filter(|p| p.ssid == row.key.ssid && row.requires.accepts(p.requires))
            .filter(|p| p.interface.as_deref().is_none_or(|name| name == interface))
            .max_by_key(|p| {
                (
                    row.connected && active_profile == Some(&p.path),
                    p.used,
                    &p.path,
                )
            });
        if let Some(saved) = saved {
            row.key.profile = saved.path.clone();
            row.profile_name = saved.name.clone();
        }
    }
    rows.sort_by(|a, b| {
        b.connected
            .cmp(&a.connected)
            .then_with(|| b.signal.cmp(&a.signal))
            .then_with(|| a.name.cmp(&b.name))
    });
    rows
}

/// Why a connection attempt ended, from the NMDeviceStateReason.
pub(super) fn failure(reason: u32, new_password: bool, saved: bool) -> &'static str {
    match reason {
        7 if new_password => "The password was not accepted.",
        7 if saved => "The saved password was not accepted. Change it in network settings.",
        7..=11 if new_password || saved => "Could not join. Check the password and the signal.",
        5 | 15..=17 => "The network gave this computer no address.",
        53 => "The network is no longer in range.",
        _ => "Could not connect to this network.",
    }
}
