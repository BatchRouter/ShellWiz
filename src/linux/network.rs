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

pub(super) struct Wifi {
    pub id: InterfaceId,
    pub name: String,
    pub status: &'static str,
    pub networks: Result<Vec<Nearby>, WifiError>,
    pub scan_error: Option<WifiError>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Security {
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
struct Requires {
    security: Security,
    psk: bool,
    sae: bool,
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
    fn from_flags(flags: u32, wpa: u32, rsn: u32) -> Self {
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
    fn from_key_mgmt(key_mgmt: Option<&str>) -> Self {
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
pub(super) struct NetworkKey {
    ssid: Vec<u8>,
    security: Security,
    /// D-Bus path of a saved connection, or empty.
    profile: String,
}

pub(super) struct Nearby {
    pub key: NetworkKey,
    pub name: String,
    pub connected: bool,
    pub signal: u32,
    requires: Requires,
    profile_name: String,
    access_point: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WifiAction {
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
    pub fn is_saved(&self) -> bool {
        !self.key.profile.is_empty()
    }
    pub fn profile_label(&self) -> Option<String> {
        (!self.profile_name.is_empty() && self.profile_name != self.name)
            .then(|| self.profile_name.clone())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WifiError {
    AccessDenied,
    RadioOff,
    ServiceUnavailable,
    Failed,
}

impl WifiError {
    pub fn message(self) -> String {
        match self {
            Self::AccessDenied => "You do not have permission to change the network.",
            Self::RadioOff => "Wi-Fi is turned off. Turn it on in network settings.",
            Self::ServiceUnavailable => "NetworkManager is not running.",
            Self::Failed => "NetworkManager could not read or change Wi-Fi.",
        }
        .into()
    }

    /// From a D-Bus error name.
    fn named(name: &str) -> Self {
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

/// A Wi-Fi password, overwritten when dropped. Never printed or logged.
pub(super) struct Secret(String);

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

fn wipe(text: &mut String) {
    // Zero bytes are valid UTF-8.
    unsafe { text.as_bytes_mut() }.fill(0);
    std::hint::black_box(&*text);
    text.clear();
}

/// WPA passphrases are 8 to 63 characters, or 64 hex digits. WPA3 has no minimum.
fn usable_password(password: &str, psk: bool) -> bool {
    match password.len() {
        0 => false,
        _ if !psk => true,
        8..=63 => true,
        64 => password.bytes().all(|b| b.is_ascii_hexdigit()),
        _ => false,
    }
}

/// The password box under a new secured network.
#[derive(Default)]
pub(super) struct PasswordField {
    text: RefCell<String>,
    ctx: RefCell<Option<egui::Context>>,
}

impl Drop for PasswordField {
    fn drop(&mut self) {
        // The panel can close while the box is still open.
        if let Some(ctx) = self.ctx.take() {
            self.clear(&ctx);
        }
        wipe(self.text.get_mut());
    }
}

impl PasswordField {
    const ID: &str = "wifi-password";

    pub fn clear(&self, ctx: &egui::Context) {
        wipe(&mut self.text.borrow_mut());
        let id = egui::Id::new(Self::ID);
        ctx.data_mut(|data| {
            // The text field keeps an undo history, which holds the password.
            data.remove::<egui::text_edit::TextEditState>(id);
            data.remove::<bool>(id);
        });
    }

    /// `Some(Some(_))` joins with that password, `Some(None)` cancels.
    pub fn ask(&self, ui: &mut Ui, row: &Nearby, enabled: bool) -> Option<Option<Secret>> {
        self.ctx.replace(Some(ui.ctx().clone()));
        let mut text = self.text.borrow_mut();
        // Reserve once, so typing never leaves copies behind in freed memory.
        if text.capacity() < 256 {
            text.reserve(256);
        }
        let id = egui::Id::new(Self::ID);
        // Focus the box when it opens, then leave focus alone.
        let new = ui.ctx().data(|data| data.get_temp::<bool>(id)).is_none();
        let field = ui.add(
            egui::TextEdit::singleline(&mut *text)
                .id(id)
                .password(true)
                .char_limit(64)
                .hint_text("Wi-Fi password")
                .desired_width(f32::INFINITY),
        );
        if new && !field.has_focus() {
            field.request_focus();
        }
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let usable = usable_password(&text, row.requires.psk);
        let (join, cancel) = ui
            .horizontal_wrapped(|ui| {
                (
                    ui.add_enabled(enabled && usable, Button::primary(Icon::Link, "Join"))
                        .clicked(),
                    ui.add(Button::quiet(Icon::Back, "Cancel")).clicked(),
                )
            })
            .inner;
        if new {
            // A box opened near the bottom would hide its own buttons.
            ui.scroll_to_cursor(None);
        }
        ui.ctx().data_mut(|data| data.insert_temp(id, true));
        let secret = (join || (entered && enabled && usable)).then(|| Secret(text.clone()));
        drop(text);
        if secret.is_none() && !cancel {
            return None;
        }
        self.clear(ui.ctx());
        Some(secret)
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

struct AccessPoint {
    path: String,
    ssid: Vec<u8>,
    signal: u32,
    requires: Requires,
}

struct Profile {
    path: String,
    name: String,
    ssid: Vec<u8>,
    requires: Requires,
    /// The only interface this profile may use.
    interface: Option<String>,
    used: u64,
}

fn profile(path: String, settings: &Settings) -> Option<Profile> {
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
fn merge(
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
fn failure(reason: u32, new_password: bool, saved: bool) -> &'static str {
    match reason {
        7 if new_password => "The password was not accepted.",
        7 if saved => "The saved password was not accepted. Change it in network settings.",
        7..=11 if new_password || saved => "Could not join. Check the password and the signal.",
        5 | 15..=17 => "The network gave this computer no address.",
        53 => "The network is no longer in range.",
        _ => "Could not connect to this network.",
    }
}

const CHANGED: &str = "The Wi-Fi network changed. Review the refreshed list and try again.";

struct Nm(Connection);

impl Nm {
    fn call<B, R>(&self, path: &str, interface: &str, method: &str, body: &B) -> zbus::Result<R>
    where
        B: serde::Serialize + DynamicType,
        R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
    {
        self.0
            .call_method(Some(SERVICE), path, Some(interface), method, body)?
            .body()
            .deserialize()
    }

    fn props(&self, path: &str, interface: &str) -> zbus::Result<Props> {
        self.call(
            path,
            "org.freedesktop.DBus.Properties",
            "GetAll",
            &interface,
        )
    }

    fn run(&self, request: Request) -> Update {
        let mut message = None;
        let mut scans = HashMap::new();
        match request {
            Request::Adapters | Request::Read => {}
            Request::Refresh => scans = self.scan(),
            Request::Connect(id, key) => {
                message = Some(said(self.connect(id, &key, None), "Wi-Fi connected."));
            }
            Request::Join(id, key, secret) => {
                message = Some(said(
                    self.connect(id, &key, Some(secret)),
                    "Wi-Fi connected.",
                ));
            }
            Request::Disconnect(id, key) => {
                message = Some(said(self.disconnect(id, &key), "Wi-Fi disconnected."));
            }
        }
        let mut snapshot = self.snapshot();
        for wifi in snapshot.wifi.iter_mut().flatten() {
            wifi.scan_error = scans.remove(&wifi.id);
        }
        Update { snapshot, message }
    }

    fn devices(&self) -> Result<Vec<(String, Kind, Props)>, WifiError> {
        let mut devices = Vec::new();
        for path in objects(&self.props(ROOT, SERVICE)?, "Devices") {
            // A device can disappear between the two calls.
            let Ok(props) = self.props(&path, DEVICE) else {
                continue;
            };
            let kind = match number(&props, "DeviceType") {
                1 => Kind::Ethernet,
                2 => Kind::Wifi,
                _ => continue,
            };
            devices.push((path, kind, props));
        }
        Ok(devices)
    }

    fn snapshot(&self) -> Snapshot {
        let devices = match self.devices() {
            Ok(devices) => devices,
            Err(error) => {
                return Snapshot {
                    adapters: Err(0),
                    wifi: Err(error),
                };
            }
        };
        let mut adapters: Vec<_> = devices
            .iter()
            .map(|(path, kind, props)| self.adapter(path, *kind, props, &devices))
            .collect();
        adapters.sort_by_key(|row| (!row.connected, row.gateways.is_empty(), row.kind, row.index));
        Snapshot {
            adapters: Ok(adapters),
            wifi: self.wifi(&devices),
        }
    }

    fn adapter(
        &self,
        path: &str,
        kind: Kind,
        props: &Props,
        all: &[(String, Kind, Props)],
    ) -> Adapter {
        let state = number(props, "State");
        let connected = state == ACTIVATED;
        // The interface name only helps when there are two of a kind.
        let mut name = kind.label().to_owned();
        if all.iter().filter(|device| device.1 == kind).count() > 1
            && let Some(interface) = get::<String>(props, "Interface")
        {
            name = format!("{name} ({interface})");
        }
        let ip = object(props, "Ip4Config")
            .and_then(|config| {
                self.props(&config, "org.freedesktop.NetworkManager.IP4Config")
                    .ok()
            })
            .unwrap_or_default();
        let addresses = get::<Vec<Props>>(&ip, "AddressData")
            .unwrap_or_default()
            .iter()
            .filter_map(|data| get::<String>(data, "address")?.parse().ok())
            .collect();
        let gateways = get::<String>(&ip, "Gateway")
            .and_then(|gateway| gateway.parse().ok())
            .into_iter()
            .collect();
        // Wired speed is in Mbit/s, the Wi-Fi bit rate in kbit/s.
        let (interface, property, unit) = match kind {
            Kind::Ethernet => (
                "org.freedesktop.NetworkManager.Device.Wired",
                "Speed",
                1_000_000,
            ),
            Kind::Wifi => (WIRELESS, "Bitrate", 1_000),
        };
        let speed = self
            .props(path, interface)
            .map_or(0, |props| u64::from(number(&props, property)) * unit);
        Adapter {
            index: InterfaceId::of(path).0 as u32,
            name,
            kind,
            connected,
            status: status(state, kind),
            addresses,
            gateways,
            receive_speed: speed,
            transmit_speed: speed,
        }
    }

    fn wifi(&self, devices: &[(String, Kind, Props)]) -> Result<Vec<Wifi>, WifiError> {
        let manager = self.props(ROOT, SERVICE)?;
        let cards: Vec<_> = devices.iter().filter(|d| d.1 == Kind::Wifi).collect();
        if cards.is_empty() {
            return Ok(Vec::new());
        }
        let enabled = |name| get::<bool>(&manager, name).unwrap_or(true);
        if !enabled("WirelessEnabled") || !enabled("WirelessHardwareEnabled") {
            return Err(WifiError::RadioOff);
        }
        let profiles = self.profiles();
        Ok(cards
            .iter()
            .map(|(path, kind, props)| Wifi {
                id: InterfaceId::of(path),
                name: get(props, "Interface").unwrap_or_else(|| "Wi-Fi".into()),
                status: status(number(props, "State"), *kind),
                networks: match &profiles {
                    Ok(profiles) => self.nearby(path, props, profiles),
                    Err(error) => Err(*error),
                },
                scan_error: None,
            })
            .collect())
    }

    /// Saved Wi-Fi connections. GetSettings leaves out the secrets.
    fn profiles(&self) -> Result<Vec<Profile>, WifiError> {
        let settings = self.props(SETTINGS, "org.freedesktop.NetworkManager.Settings")?;
        Ok(objects(&settings, "Connections")
            .into_iter()
            .filter_map(|path| {
                let settings: Settings = self.call(&path, PROFILE, "GetSettings", &()).ok()?;
                profile(path, &settings)
            })
            .collect())
    }

    fn nearby(
        &self,
        path: &str,
        device: &Props,
        profiles: &[Profile],
    ) -> Result<Vec<Nearby>, WifiError> {
        let wireless = self.props(path, WIRELESS)?;
        let points = objects(&wireless, "AccessPoints")
            .into_iter()
            .filter_map(|path| {
                let props = self
                    .props(&path, "org.freedesktop.NetworkManager.AccessPoint")
                    .ok()?;
                Some(AccessPoint {
                    ssid: get(&props, "Ssid")?,
                    signal: u32::from(get::<u8>(&props, "Strength").unwrap_or(0)).min(100),
                    requires: Requires::from_flags(
                        number(&props, "Flags"),
                        number(&props, "WpaFlags"),
                        number(&props, "RsnFlags"),
                    ),
                    path,
                })
            })
            .collect();
        let connected = number(device, "State") == ACTIVATED;
        let active_point = object(&wireless, "ActiveAccessPoint").filter(|_| connected);
        let active_profile = object(device, "ActiveConnection")
            .and_then(|active| self.props(&active, ACTIVE).ok())
            .and_then(|props| object(&props, "Connection"));
        Ok(merge(
            points,
            active_point.as_deref(),
            active_profile.as_deref(),
            profiles,
            &get::<String>(device, "Interface").unwrap_or_default(),
        ))
    }

    fn last_scan(&self, path: &str) -> Option<i64> {
        get(&self.props(path, WIRELESS).ok()?, "LastScan")
    }

    /// Asks every Wi-Fi device to scan and waits a while for the results.
    fn scan(&self) -> HashMap<InterfaceId, WifiError> {
        let mut errors = HashMap::new();
        let mut waiting = Vec::new();
        for (path, kind, _) in self.devices().unwrap_or_default() {
            if kind != Kind::Wifi {
                continue;
            }
            let before = self.last_scan(&path);
            let options: HashMap<&str, Value> = HashMap::new();
            match self.call::<_, ()>(&path, WIRELESS, "RequestScan", &options) {
                Ok(()) => waiting.push((path, before)),
                // It scanned moments ago or is scanning now.
                Err(zbus::Error::MethodError(name, ..)) if name.ends_with(".NotAllowed") => {}
                Err(error) => {
                    errors.insert(InterfaceId::of(&path), error.into());
                }
            }
        }
        let deadline = Instant::now() + SCAN_LIMIT;
        while !waiting.is_empty() && Instant::now() < deadline {
            thread::sleep(POLL);
            waiting.retain(|(path, before)| self.last_scan(path) == *before);
        }
        for (path, _) in waiting {
            errors.insert(InterfaceId::of(&path), WifiError::Failed);
        }
        errors
    }

    /// The row the person picked, if it still looks the way they saw it.
    fn find(&self, id: InterfaceId, key: &NetworkKey) -> Result<Nearby, String> {
        let device = self
            .props(&id.path(), DEVICE)
            .map_err(|error| WifiError::from(error).message())?;
        let profiles = self.profiles().map_err(WifiError::message)?;
        self.nearby(&id.path(), &device, &profiles)
            .map_err(WifiError::message)?
            .into_iter()
            .find(|row| row.key == *key)
            .ok_or_else(|| CHANGED.into())
    }

    fn connect(
        &self,
        id: InterfaceId,
        key: &NetworkKey,
        secret: Option<Secret>,
    ) -> Result<(), String> {
        let row = self.find(id, key)?;
        let wanted = if secret.is_some() {
            WifiAction::Password
        } else {
            WifiAction::Connect
        };
        if row.action() != wanted {
            return Err(CHANGED.into());
        }
        let device = id.path();
        let device_path = path(&device)?;
        let point = path(&row.access_point)?;
        let refused = |error: zbus::Error| WifiError::from(error).message();
        let new_password = secret.is_some();
        let (created, active) = if row.is_saved() {
            let active: OwnedObjectPath = self
                .call(
                    ROOT,
                    SERVICE,
                    "ActivateConnection",
                    &(path(&row.key.profile)?, device_path, point),
                )
                .map_err(refused)?;
            (None, active)
        } else {
            // NetworkManager fills in everything else from the access point.
            let mut security: HashMap<&str, Value> = HashMap::new();
            match &secret {
                Some(secret) => {
                    let key_mgmt = if row.requires.psk { "wpa-psk" } else { "sae" };
                    security.insert("key-mgmt", key_mgmt.into());
                    security.insert("psk", secret.0.as_str().into());
                }
                None if row.key.security == Security::Enhanced => {
                    security.insert("key-mgmt", "owe".into());
                }
                None => {}
            }
            let mut settings = HashMap::new();
            if !security.is_empty() {
                settings.insert("802-11-wireless-security", security);
            }
            let (created, active): (OwnedObjectPath, OwnedObjectPath) = self
                .call(
                    ROOT,
                    SERVICE,
                    "AddAndActivateConnection",
                    &(settings, device_path, point),
                )
                .map_err(refused)?;
            (Some(created), active)
        };
        drop(secret);
        self.wait(&device, active.as_str(), new_password, created)
    }

    /// Waits for the connection. A profile made here is removed if it never
    /// worked, so a wrong password is not remembered.
    fn wait(
        &self,
        device: &str,
        active: &str,
        new_password: bool,
        created: Option<OwnedObjectPath>,
    ) -> Result<(), String> {
        let deadline = Instant::now() + CONNECT_LIMIT;
        let (mut stage, mut reason) = (0, 0);
        let message = loop {
            let state = self
                .props(active, ACTIVE)
                .map(|props| number(&props, "State"));
            if let Ok(props) = self.props(device, DEVICE)
                && object(&props, "ActiveConnection").as_deref() == Some(active)
            {
                stage = number(&props, "State");
                if let Some((_, why)) = get::<(u32, u32)>(&props, "StateReason")
                    && why != 0
                {
                    reason = why;
                }
            }
            match state {
                Ok(2) => return Ok(()),
                // With our password already given, asking again means it was wrong.
                // A saved profile may get its password from the desktop's agent.
                _ if new_password && stage == NEED_AUTH => break failure(7, true, false),
                Ok(4) | Err(_) => break failure(reason, new_password, created.is_none()),
                _ => {}
            }
            if Instant::now() >= deadline {
                if stage == NEED_AUTH {
                    return Err("Waiting for the password. Answer the system prompt.".into());
                }
                if stage >= IP_CONFIG {
                    return Err("Joined, but still waiting for an address.".into());
                }
                break "NetworkManager did not confirm the connection.";
            }
            thread::sleep(POLL);
        };
        if let Some(created) = created
            && self
                .call::<_, ()>(created.as_str(), PROFILE, "Delete", &())
                .is_err()
        {
            return Err(format!("{message} Remove the network in network settings."));
        }
        Err(message.into())
    }

    fn disconnect(&self, id: InterfaceId, key: &NetworkKey) -> Result<(), String> {
        if !self.find(id, key)?.connected {
            return Err(CHANGED.into());
        }
        let device = id.path();
        self.call::<_, ()>(&device, DEVICE, "Disconnect", &())
            .map_err(|error| WifiError::from(error).message())?;
        let deadline = Instant::now() + DISCONNECT_LIMIT;
        loop {
            let props = self
                .props(&device, DEVICE)
                .map_err(|error| WifiError::from(error).message())?;
            if number(&props, "State") <= DISCONNECTED {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("NetworkManager has not confirmed the change.".into());
            }
            thread::sleep(POLL);
        }
    }
}

fn path(text: &str) -> Result<ObjectPath<'_>, String> {
    ObjectPath::try_from(text).map_err(|_| CHANGED.into())
}

fn said(result: Result<(), String>, done: &str) -> String {
    result.map_or_else(|error| error, |()| done.into())
}

#[derive(Clone, Copy)]
pub(super) enum Page {
    Network,
    Wifi,
    Location,
}

/// The running desktop's network page, then NetworkManager's own editor.
fn settings_commands(desktop: &str, page: Page) -> Vec<&'static [&'static str]> {
    let has = |name: &str| desktop.split(':').any(|d| d.eq_ignore_ascii_case(name));
    let mut commands: Vec<&[&str]> = Vec::new();
    if has("X-Cinnamon") || has("Cinnamon") {
        commands.push(&["cinnamon-settings", "network"]);
    } else if has("GNOME") || has("Unity") {
        commands.push(match page {
            Page::Wifi => &["gnome-control-center", "wifi"],
            _ => &["gnome-control-center", "network"],
        });
    } else if has("KDE") {
        commands.push(&["systemsettings", "kcm_networkmanagement"]);
        commands.push(&["systemsettings5", "kcm_networkmanagement"]);
    }
    commands.push(&["nm-connection-editor"]);
    commands
}

pub(super) fn open_settings(page: Page) -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    settings_commands(&desktop, page)
        .into_iter()
        .any(|command| {
            let Ok(mut child) = Command::new(command[0]).args(&command[1..]).spawn() else {
                return false;
            };
            // Collect the exit status so no dead process is left behind.
            thread::spawn(move || child.wait());
            true
        })
}

#[cfg(test)]
#[path = "network_mock.rs"]
mod mock;

#[cfg(test)]
mod tests {
    use super::*;

    fn point(path: &str, name: &str, signal: u32, rsn: u32) -> AccessPoint {
        AccessPoint {
            path: path.into(),
            ssid: name.into(),
            signal,
            requires: Requires::from_flags(u32::from(rsn != 0), 0, rsn),
        }
    }

    fn saved(path: &str, name: &str, key_mgmt: &str, used: u64) -> Profile {
        Profile {
            path: path.into(),
            name: name.into(),
            ssid: name.into(),
            requires: Requires::from_key_mgmt(Some(key_mgmt)),
            interface: None,
            used,
        }
    }

    #[test]
    fn access_point_flags_give_the_security() {
        let kind = |flags, wpa, rsn| Requires::from_flags(flags, wpa, rsn).security;
        assert_eq!(kind(0, 0, 0), Security::Open);
        assert_eq!(kind(1, 0, 0), Security::Wep);
        assert_eq!(kind(1, 0x100, 0), Security::Personal);
        assert_eq!(kind(1, 0, 0x400), Security::Personal);
        assert_eq!(kind(1, 0, 0x200), Security::Enterprise);
        assert_eq!(kind(1, 0, 0x2000), Security::Enterprise);
        assert_eq!(kind(1, 0, 0x800), Security::Enhanced);
        // The open half of an enhanced-open transition pair.
        assert_eq!(kind(0, 0, 0x1000), Security::Open);
    }

    #[test]
    fn nearby_rows_merge_by_name_and_security_and_skip_hidden_names() {
        let mut pinned = saved("/s/3", "Cafe", "wpa-psk", 9);
        pinned.interface = Some("other0".into());
        let profiles = [
            saved("/s/1", "Home", "wpa-psk", 1),
            saved("/s/2", "Home", "wpa-psk", 5),
            pinned,
        ];
        let rows = merge(
            vec![
                point("/a/1", "Home", 40, 0x100),
                point("/a/2", "Home", 80, 0x400),
                point("/a/3", "Home", 90, 0),
                point("/a/4", "", 99, 0),
                point("/a/5", "\0\0", 99, 0),
                point("/a/6", "Cafe", 30, 0x100),
                point("/a/7", "Office", 100, 0x200),
            ],
            Some("/a/1"),
            Some("/s/1"),
            &profiles,
            "wlan0",
        );
        let shown: Vec<_> = rows
            .iter()
            .map(|r| (r.name.as_str(), r.security(), r.signal, r.action()))
            .collect();
        assert_eq!(
            shown,
            [
                ("Home", "Secured", 80, WifiAction::Disconnect),
                ("Office", "Enterprise", 100, WifiAction::WindowsSettings),
                ("Home", "Open", 90, WifiAction::Connect),
                ("Cafe", "Secured", 30, WifiAction::Password),
            ]
        );
        // The profile in use wins over a more recently used one.
        assert_eq!(rows[0].key.profile, "/s/1");
        assert_eq!(rows[0].access_point, "/a/2");
        assert!(rows[0].requires.psk && rows[0].requires.sae);
        assert!(!rows[2].is_saved(), "an open row has no secured profile");
    }

    #[test]
    fn a_wpa3_profile_does_not_match_a_wpa2_only_network() {
        let profiles = [saved("/s/1", "Home", "sae", 1)];
        let rows = |rsn| {
            merge(
                vec![point("/a/1", "Home", 50, rsn)],
                None,
                None,
                &profiles,
                "wlan0",
            )
        };
        assert!(!rows(0x100)[0].is_saved());
        assert!(rows(0x500)[0].is_saved());
    }

    #[test]
    fn names_that_are_not_text_are_cleaned() {
        assert_eq!(label(b"Line\n\xff"), "Line\u{fffd}\u{fffd}");
    }

    #[test]
    fn passwords_follow_the_wpa_lengths() {
        assert!(!usable_password("", false));
        assert!(usable_password("short", false));
        assert!(!usable_password("short", true));
        assert!(usable_password("long enough", true));
        assert!(!usable_password(&"g".repeat(64), true));
        assert!(usable_password(&"a".repeat(64), true));
        let mut text = String::from("secret");
        wipe(&mut text);
        assert!(text.is_empty());
    }

    #[test]
    fn errors_and_reasons_map_to_plain_messages() {
        for (name, error) in [
            (
                "org.freedesktop.DBus.Error.ServiceUnknown",
                WifiError::ServiceUnavailable,
            ),
            (
                "org.freedesktop.NetworkManager.PermissionDenied",
                WifiError::AccessDenied,
            ),
            (
                "org.freedesktop.NetworkManager.Settings.NotAuthorized",
                WifiError::AccessDenied,
            ),
            (
                "org.freedesktop.NetworkManager.UnknownDevice",
                WifiError::Failed,
            ),
        ] {
            assert_eq!(WifiError::named(name), error);
        }
        assert_eq!(failure(7, true, false), "The password was not accepted.");
        assert!(failure(7, false, true).contains("saved password"));
        assert!(failure(11, true, false).contains("Check the password"));
        assert_eq!(
            failure(53, false, false),
            "The network is no longer in range."
        );
        assert_eq!(
            failure(8, false, false),
            "Could not connect to this network."
        );
    }

    #[test]
    #[ignore = "reads properties from the real NetworkManager; reports counts only"]
    fn native_network_discovery_counts() {
        let nm = Nm(Builder::system().unwrap().build().unwrap());
        let devices = nm.devices().expect("NetworkManager discovery failed");
        for (path, kind, props) in &devices {
            let adapter = nm.adapter(path, *kind, props, &devices);
            let nearby = (*kind == Kind::Wifi).then(|| nm.nearby(path, props, &[]).unwrap());
            println!(
                "{}: {}, {} addresses, {} gateways, speed {}, nearby {:?}, connected {:?}",
                adapter.kind.label(),
                adapter.status,
                adapter.addresses.len(),
                adapter.gateways.len(),
                adapter.receive_speed,
                nearby.as_ref().map(Vec::len),
                nearby.map(|rows| rows.iter().filter(|row| row.connected).count()),
            );
        }
    }

    #[test]
    fn settings_follow_the_desktop_and_fall_back_to_the_editor() {
        let first = |desktop| settings_commands(desktop, Page::Wifi)[0];
        assert_eq!(first("X-Cinnamon"), ["cinnamon-settings", "network"]);
        assert_eq!(first("ubuntu:GNOME"), ["gnome-control-center", "wifi"]);
        assert_eq!(first("KDE"), ["systemsettings", "kcm_networkmanagement"]);
        assert_eq!(first(""), ["nm-connection-editor"]);
    }
}
