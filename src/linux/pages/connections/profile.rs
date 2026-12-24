//! One saved profile: its settings as the network service keeps them, the form
//! made from them, and the changes written back. Only edited keys are touched,
//! so settings this page does not know stay as they are.
use std::collections::HashMap;
use std::net::IpAddr;

use zbus::zvariant::{OwnedValue, Value};

use super::addresses::{self, Route};

#[path = "check.rs"]
mod checks;
pub use checks::{Field, PASSWORD_RULE, Problems, check, usable_password};

pub type Group = HashMap<String, OwnedValue>;
pub type Settings = HashMap<String, Group>;

pub const WIFI: &str = "802-11-wireless";
pub const WIRED: &str = "802-3-ethernet";
pub const SECURITY: &str = "802-11-wireless-security";
pub const EAP: &str = "802-1x";

pub fn get<T: TryFrom<OwnedValue>>(group: &Group, key: &str) -> Option<T> {
    group.get(key)?.try_clone().ok()?.try_into().ok()
}

fn read<T: TryFrom<OwnedValue>>(settings: &Settings, group: &str, key: &str) -> Option<T> {
    get(settings.get(group)?, key)
}

pub fn owned<'a>(value: impl Into<Value<'a>>) -> OwnedValue {
    // Only file descriptors can fail here, and there are none.
    value.into().try_to_owned().expect("a plain value")
}

fn put<'a>(settings: &mut Settings, group: &str, key: &str, value: impl Into<Value<'a>>) {
    settings
        .entry(group.into())
        .or_default()
        .insert(key.into(), owned(value));
}

fn remove(settings: &mut Settings, group: &str, key: &str) {
    if let Some(group) = settings.get_mut(group) {
        group.remove(key);
    }
}

/// An empty text means the setting is not there at all.
fn put_text(settings: &mut Settings, group: &str, key: &str, value: &str) {
    if value.is_empty() {
        remove(settings, group, key);
    } else {
        put(settings, group, key, value);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Wifi,
    Wired,
    Hotspot,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Wifi => "Wi-Fi",
            Self::Wired => "Wired",
            Self::Hotspot => "Hotspot",
        }
    }
}

/// The kind of a profile this page lists. VPN, loopback, tunnels, bridges and
/// the ports containers make are left out.
pub fn listed(settings: &Settings) -> Option<Kind> {
    let connection = settings.get("connection")?;
    let text = |key| get::<String>(connection, key).unwrap_or_default();
    let interface = text("interface-name");
    let made_by_software = ["docker", "br-", "veth", "virbr", "tun", "tap", "vnet"]
        .iter()
        .any(|start| interface.starts_with(start))
        || interface == "lo";
    let port = ["master", "controller", "slave-type", "port-type"]
        .iter()
        .any(|key| !text(key).is_empty());
    if made_by_software || port {
        return None;
    }
    match text("type").as_str() {
        WIRED => Some(Kind::Wired),
        WIFI if read::<String>(settings, WIFI, "mode").is_some_and(|mode| mode == "ap") => {
            Some(Kind::Hotspot)
        }
        WIFI => Some(Kind::Wifi),
        _ => None,
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct IpForm {
    pub method: String,
    pub addresses: String,
    pub gateway: String,
    pub dns: String,
    pub search: String,
    pub routes: String,
    pub own_only: bool,
    /// IPv6 privacy addresses: -1 default, 0 off, 1 prefer fixed, 2 prefer temporary.
    pub privacy: i32,
}

impl IpForm {
    /// Whether this method can have addresses, name servers and routes.
    pub fn configurable(&self) -> bool {
        matches!(self.method.as_str(), "auto" | "manual" | "shared" | "dhcp")
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Mac {
    #[default]
    Default,
    Real,
    Random,
    Stable,
    Own,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct LinkForm {
    pub bssid: String,
    pub band: String,
    pub mac: Mac,
    pub own_mac: String,
    pub mtu: String,
    pub fixed_speed: bool,
    pub speed: String,
    pub half_duplex: bool,
    pub wake: u32,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Auth {
    #[default]
    Open,
    Wpa2,
    Wpa3,
    Company,
    /// Something this page does not change.
    Other,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct SecurityForm {
    pub auth: Auth,
    /// Empty keeps the saved password.
    pub password: String,
    pub eap: String,
    pub identity: String,
    pub anonymous: String,
    pub ca: String,
    pub client: String,
    pub key: String,
    pub key_password: String,
    pub inner: String,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Form {
    pub name: String,
    pub automatic: bool,
    pub priority: String,
    pub metered: i32,
    pub everyone: bool,
    pub v4: IpForm,
    pub v6: IpForm,
    pub link: LinkForm,
    pub security: SecurityForm,
}

impl Drop for Form {
    fn drop(&mut self) {
        wipe(&mut self.security.password);
        wipe(&mut self.security.key_password);
    }
}

/// Overwrites a typed password before its memory is given back.
pub fn wipe(text: &mut String) {
    // SAFETY: zero bytes are valid UTF-8.
    unsafe { text.as_bytes_mut() }.fill(0);
    std::hint::black_box(&*text);
    text.clear();
}

/// Certificates are stored as `file://` and the path, ending with a zero byte.
/// `None` for one that is stored inside the profile.
fn file_of(bytes: &[u8]) -> Option<String> {
    let path = bytes.strip_prefix(b"file://")?;
    let path = path.strip_suffix(&[0]).unwrap_or(path);
    String::from_utf8(path.to_vec()).ok()
}

pub const STORED: &str = "stored in this profile";

fn certificate(settings: &Settings, key: &str) -> String {
    match read::<Vec<u8>>(settings, EAP, key) {
        Some(bytes) => file_of(&bytes).unwrap_or_else(|| STORED.into()),
        None => String::new(),
    }
}

fn maps(settings: &Settings, group: &str, key: &str) -> Vec<Group> {
    read(settings, group, key).unwrap_or_default()
}

fn address_of(data: &Group) -> Option<String> {
    let address = get::<String>(data, "address")?;
    Some(format!("{address}/{}", get::<u32>(data, "prefix")?))
}

fn route_of(data: &Group) -> Option<String> {
    let mut text = format!(
        "{}/{}",
        get::<String>(data, "dest")?,
        get::<u32>(data, "prefix")?
    );
    if let Some(gateway) = get::<String>(data, "next-hop") {
        text = format!("{text} via {gateway}");
    }
    if let Some(metric) = get::<u32>(data, "metric") {
        text = format!("{text} metric {metric}");
    }
    Some(text)
}

/// Name servers, from the new list of texts or the old list of numbers.
fn name_servers(settings: &Settings, group: &str) -> Vec<String> {
    if let Some(data) = read::<Vec<String>>(settings, group, "dns-data") {
        return data;
    }
    if group == "ipv4" {
        read::<Vec<u32>>(settings, group, "dns")
            .unwrap_or_default()
            .into_iter()
            .map(|number| IpAddr::from(number.to_ne_bytes()).to_string())
            .collect()
    } else {
        read::<Vec<Vec<u8>>>(settings, group, "dns")
            .unwrap_or_default()
            .into_iter()
            .filter_map(|bytes| <[u8; 16]>::try_from(bytes).ok())
            .map(|bytes| IpAddr::from(bytes).to_string())
            .collect()
    }
}

fn ip_form(settings: &Settings, group: &str) -> IpForm {
    let text = |key| read::<String>(settings, group, key).unwrap_or_default();
    let list = |key, show: fn(&Group) -> Option<String>| {
        let found: Vec<_> = maps(settings, group, key).iter().filter_map(show).collect();
        found.join("\n")
    };
    IpForm {
        method: read(settings, group, "method").unwrap_or_else(|| "auto".into()),
        addresses: list("address-data", address_of),
        gateway: text("gateway"),
        dns: name_servers(settings, group).join(", "),
        search: read::<Vec<String>>(settings, group, "dns-search")
            .unwrap_or_default()
            .join(", "),
        routes: list("route-data", route_of),
        own_only: read(settings, group, "never-default").unwrap_or(false),
        privacy: read(settings, group, "ip6-privacy").unwrap_or(-1),
    }
}

/// The settings group of the adapter.
fn link_group(kind: Kind) -> &'static str {
    match kind {
        Kind::Wired => WIRED,
        Kind::Wifi | Kind::Hotspot => WIFI,
    }
}

fn link_form(settings: &Settings, kind: Kind) -> LinkForm {
    let group = link_group(kind);
    let assigned = read::<String>(settings, group, "assigned-mac-address").or_else(|| {
        read::<Vec<u8>>(settings, group, "cloned-mac-address")
            .map(|bytes| addresses::mac_text(&bytes))
    });
    let (mac, own_mac) = match assigned.as_deref() {
        None | Some("") => (Mac::Default, String::new()),
        Some("permanent") => (Mac::Real, String::new()),
        Some("random") => (Mac::Random, String::new()),
        Some("stable") => (Mac::Stable, String::new()),
        Some(other) => (Mac::Own, other.to_owned()),
    };
    let speed: u32 = read(settings, group, "speed").unwrap_or(0);
    LinkForm {
        bssid: read::<Vec<u8>>(settings, group, "bssid")
            .map(|bytes| addresses::mac_text(&bytes))
            .unwrap_or_default(),
        band: read(settings, group, "band").unwrap_or_default(),
        mac,
        own_mac,
        mtu: read::<u32>(settings, group, "mtu")
            .filter(|&mtu| mtu != 0)
            .map(|mtu| mtu.to_string())
            .unwrap_or_default(),
        fixed_speed: speed != 0,
        speed: if speed == 0 {
            "1000".into()
        } else {
            speed.to_string()
        },
        half_duplex: read::<String>(settings, group, "duplex").is_some_and(|d| d == "half"),
        wake: read(settings, group, "wake-on-lan").unwrap_or(1),
    }
}

fn security_form(settings: &Settings) -> SecurityForm {
    let auth = match read::<String>(settings, SECURITY, "key-mgmt").as_deref() {
        // A wired profile can sign in without any Wi-Fi security.
        None if settings.contains_key(EAP) => Auth::Company,
        None => Auth::Open,
        Some("wpa-psk") => Auth::Wpa2,
        Some("sae") => Auth::Wpa3,
        Some("wpa-eap") => Auth::Company,
        Some(_) => Auth::Other,
    };
    let text = |key| read::<String>(settings, EAP, key).unwrap_or_default();
    let eap = read::<Vec<String>>(settings, EAP, "eap")
        .and_then(|methods| methods.into_iter().next())
        .unwrap_or_else(|| "peap".into());
    let inner = read::<String>(settings, EAP, "phase2-auth")
        .or_else(|| read(settings, EAP, "phase2-autheap"))
        .unwrap_or_else(|| "mschapv2".into());
    SecurityForm {
        auth,
        password: String::new(),
        eap,
        identity: text("identity"),
        anonymous: text("anonymous-identity"),
        ca: certificate(settings, "ca-cert"),
        client: certificate(settings, "client-cert"),
        key: certificate(settings, "private-key"),
        key_password: String::new(),
        inner,
    }
}

impl Form {
    pub fn read(settings: &Settings, kind: Kind) -> Self {
        let text = |key| read::<String>(settings, "connection", key).unwrap_or_default();
        Self {
            name: text("id"),
            automatic: read(settings, "connection", "autoconnect").unwrap_or(true),
            priority: read::<i32>(settings, "connection", "autoconnect-priority")
                .unwrap_or(0)
                .to_string(),
            // 3 and 4 are guesses the service makes itself.
            metered: read::<i32>(settings, "connection", "metered")
                .filter(|value| matches!(value, 1 | 2))
                .unwrap_or(0),
            everyone: read::<Vec<String>>(settings, "connection", "permissions")
                .is_none_or(|users| users.is_empty()),
            v4: ip_form(settings, "ipv4"),
            v6: ip_form(settings, "ipv6"),
            link: link_form(settings, kind),
            security: security_form(settings),
        }
    }
}

/// Keeps the old entry, with anything else it holds, when its values stay.
fn entry_like(old: &[Group], show: fn(&Group) -> Option<String>, text: &str) -> Option<Group> {
    old.iter()
        .find(|data| show(data).is_some_and(|shown| shown == text))
        .map(|data| {
            data.iter()
                .filter_map(|(key, value)| Some((key.clone(), value.try_clone().ok()?)))
                .collect()
        })
}

fn address_data(old: &[Group], text: &str, v6: bool) -> Vec<Group> {
    addresses::entries(text)
        .filter_map(|entry| addresses::address(entry, v6))
        .map(|(address, prefix)| {
            entry_like(old, address_of, &format!("{address}/{prefix}")).unwrap_or_else(|| {
                Group::from([
                    ("address".into(), owned(address.to_string())),
                    ("prefix".into(), owned(prefix)),
                ])
            })
        })
        .collect()
}

fn route_data(old: &[Group], text: &str, v6: bool) -> Vec<Group> {
    addresses::entries(text)
        .filter_map(|entry| {
            entry_like(old, route_of, entry).or_else(|| {
                let Route {
                    dest,
                    prefix,
                    gateway,
                    metric,
                } = addresses::route(entry, v6)?;
                let mut data = Group::from([
                    ("dest".into(), owned(dest.to_string())),
                    ("prefix".into(), owned(prefix)),
                ]);
                if let Some(gateway) = gateway {
                    data.insert("next-hop".into(), owned(gateway.to_string()));
                }
                if let Some(metric) = metric {
                    data.insert("metric".into(), owned(metric));
                }
                Some(data)
            })
        })
        .collect()
}

fn put_maps(settings: &mut Settings, group: &str, key: &str, maps: Vec<Group>) {
    let maps: Vec<HashMap<String, Value>> = maps
        .into_iter()
        .map(|map| map.into_iter().map(|(k, v)| (k, v.into())).collect())
        .collect();
    put(settings, group, key, maps);
}

/// `modern` is whether the service knows `dns-data`.
fn apply_ip(settings: &mut Settings, group: &str, old: &IpForm, new: &IpForm, modern: bool) {
    if old == new {
        return;
    }
    let v6 = group == "ipv6";
    let mut new = new.clone();
    if !new.configurable() {
        for text in [
            &mut new.addresses,
            &mut new.gateway,
            &mut new.dns,
            &mut new.search,
            &mut new.routes,
        ] {
            text.clear();
        }
    } else if new.method == "shared" {
        new.gateway.clear();
    }
    let servers = name_servers(settings, group);
    let old_addresses = maps(settings, group, "address-data");
    let old_routes = maps(settings, group, "route-data");
    let present = |key: &str| settings.get(group).is_some_and(|g| g.contains_key(key));
    let (had_addresses, had_routes) = (present("address-data"), present("route-data"));
    // The old forms of these would win over, or disagree with, the new ones.
    for twin in ["addresses", "routes", "dns", "dns-data"] {
        remove(settings, group, twin);
    }
    put(settings, group, "method", new.method.as_str());
    if old.addresses != new.addresses || !had_addresses {
        let data = address_data(&old_addresses, &new.addresses, v6);
        put_maps(settings, group, "address-data", data);
    }
    if old.routes != new.routes || !had_routes {
        let data = route_data(&old_routes, &new.routes, v6);
        put_maps(settings, group, "route-data", data);
    }
    put_text(settings, group, "gateway", new.gateway.trim());
    let servers: Vec<String> = if old.dns == new.dns && new.configurable() {
        servers
    } else {
        addresses::entries(&new.dns)
            .filter_map(|e| addresses::ip(e, v6))
            .map(|ip| ip.to_string())
            .collect()
    };
    if !servers.is_empty() {
        if modern {
            put(settings, group, "dns-data", servers);
        } else {
            let ips = servers.iter().filter_map(|s| s.parse::<IpAddr>().ok());
            if v6 {
                let bytes: Vec<Vec<u8>> = ips
                    .filter_map(|ip| match ip {
                        IpAddr::V6(ip) => Some(ip.octets().to_vec()),
                        IpAddr::V4(_) => None,
                    })
                    .collect();
                put(settings, group, "dns", bytes);
            } else {
                let numbers: Vec<u32> = ips
                    .filter_map(|ip| match ip {
                        IpAddr::V4(ip) => Some(u32::from_ne_bytes(ip.octets())),
                        IpAddr::V6(_) => None,
                    })
                    .collect();
                put(settings, group, "dns", numbers);
            }
        }
    }
    if old.search != new.search {
        let search: Vec<String> = addresses::entries(&new.search).map(str::to_owned).collect();
        put(settings, group, "dns-search", search);
    }
    if old.own_only != new.own_only {
        put(settings, group, "never-default", new.own_only);
    }
    if v6 && old.privacy != new.privacy {
        put(settings, group, "ip6-privacy", new.privacy);
    }
}

fn apply_link(settings: &mut Settings, kind: Kind, old: &LinkForm, new: &LinkForm) {
    let group = link_group(kind);
    if old.mac != new.mac || old.own_mac != new.own_mac {
        remove(settings, group, "cloned-mac-address");
        let value = match new.mac {
            Mac::Default => "",
            Mac::Real => "permanent",
            Mac::Random => "random",
            Mac::Stable => "stable",
            Mac::Own => new.own_mac.trim(),
        };
        put_text(settings, group, "assigned-mac-address", value);
    }
    if old.mtu != new.mtu {
        match new.mtu.trim().parse::<u32>() {
            Ok(mtu) => put(settings, group, "mtu", mtu),
            Err(_) => remove(settings, group, "mtu"),
        }
    }
    if kind == Kind::Wired {
        if (old.fixed_speed, &old.speed, old.half_duplex)
            != (new.fixed_speed, &new.speed, new.half_duplex)
        {
            if new.fixed_speed {
                let speed: u32 = new.speed.trim().parse().unwrap_or(0);
                put(settings, group, "auto-negotiate", false);
                put(settings, group, "speed", speed);
                let duplex = if new.half_duplex { "half" } else { "full" };
                put(settings, group, "duplex", duplex);
            } else {
                put(settings, group, "auto-negotiate", true);
                remove(settings, group, "speed");
                remove(settings, group, "duplex");
            }
        }
        if old.wake != new.wake {
            put(settings, group, "wake-on-lan", new.wake);
        }
    } else {
        if old.bssid != new.bssid {
            match addresses::mac(&new.bssid) {
                Some(bytes) => put(settings, group, "bssid", bytes.to_vec()),
                None => remove(settings, group, "bssid"),
            }
        }
        if old.band != new.band {
            put_text(settings, group, "band", &new.band);
            // A channel only makes sense on its own band.
            remove(settings, group, "channel");
        }
    }
}

fn put_file(settings: &mut Settings, key: &str, old: &str, new: &str) {
    if old == new || new == STORED {
        return;
    }
    if new.is_empty() {
        remove(settings, EAP, key);
    } else {
        let mut bytes = format!("file://{new}").into_bytes();
        bytes.push(0);
        put(settings, EAP, key, bytes);
    }
}

fn apply_security(settings: &mut Settings, kind: Kind, old: &SecurityForm, new: &SecurityForm) {
    if old == new || new.auth == Auth::Other {
        return;
    }
    let wireless = kind != Kind::Wired;
    let changed = old.auth != new.auth;
    if new.auth == Auth::Open {
        settings.remove(SECURITY);
        settings.remove(EAP);
        return;
    }
    if wireless && changed {
        let key_mgmt = match new.auth {
            Auth::Wpa2 => "wpa-psk",
            Auth::Wpa3 => "sae",
            _ => "wpa-eap",
        };
        put(settings, SECURITY, "key-mgmt", key_mgmt);
    }
    if matches!(new.auth, Auth::Wpa2 | Auth::Wpa3) {
        settings.remove(EAP);
        if !new.password.is_empty() {
            put(settings, SECURITY, "psk", new.password.as_str());
        }
        return;
    }
    remove(settings, SECURITY, "psk");
    let fresh = changed || old.eap != new.eap;
    if fresh {
        put(settings, EAP, "eap", vec![new.eap.clone()]);
    }
    if old.identity != new.identity || changed {
        put_text(settings, EAP, "identity", new.identity.trim());
    }
    let tunnel = matches!(new.eap.as_str(), "peap" | "ttls");
    if tunnel && (old.anonymous != new.anonymous || changed) {
        put_text(settings, EAP, "anonymous-identity", new.anonymous.trim());
    }
    if tunnel && (old.inner != new.inner || fresh) {
        remove(settings, EAP, "phase2-autheap");
        put(settings, EAP, "phase2-auth", new.inner.as_str());
    } else if !tunnel && fresh {
        for key in ["phase2-auth", "phase2-autheap", "anonymous-identity"] {
            remove(settings, EAP, key);
        }
    }
    put_file(settings, "ca-cert", &old.ca, &new.ca);
    if new.eap == "tls" {
        put_file(settings, "client-cert", &old.client, &new.client);
        put_file(settings, "private-key", &old.key, &new.key);
        if !new.key_password.is_empty() {
            put(
                settings,
                EAP,
                "private-key-password",
                new.key_password.as_str(),
            );
        } else if fresh {
            // The key file has no password of its own.
            put(settings, EAP, "private-key-password-flags", 4u32);
        }
    } else if !new.password.is_empty() {
        put(settings, EAP, "password", new.password.as_str());
    }
}

/// Writes what differs between `old` and `new` into fresh settings.
pub fn apply(
    settings: &mut Settings,
    kind: Kind,
    old: &Form,
    new: &Form,
    modern: bool,
    user: &str,
) {
    if old.name != new.name {
        put(settings, "connection", "id", new.name.trim());
    }
    if old.automatic != new.automatic {
        put(settings, "connection", "autoconnect", new.automatic);
    }
    if old.priority != new.priority {
        let priority: i32 = new.priority.trim().parse().unwrap_or(0);
        put(settings, "connection", "autoconnect-priority", priority);
    }
    if old.metered != new.metered {
        put(settings, "connection", "metered", new.metered);
    }
    if old.everyone != new.everyone {
        let users: Vec<String> = if new.everyone {
            Vec::new()
        } else {
            vec![format!("user:{user}:")]
        };
        put(settings, "connection", "permissions", users);
    }
    apply_ip(settings, "ipv4", &old.v4, &new.v4, modern);
    apply_ip(settings, "ipv6", &old.v6, &new.v6, modern);
    apply_link(settings, kind, &old.link, &new.link);
    apply_security(settings, kind, &old.security, &new.security);
}

/// Adds the saved secrets to settings, without replacing anything.
pub fn keep_secrets(settings: &mut Settings, secrets: Settings) {
    for (name, values) in secrets {
        let group = settings.entry(name).or_default();
        for (key, value) in values {
            group.entry(key).or_insert(value);
        }
    }
}

fn named(name: &str, kind: &str) -> Settings {
    let mut settings = Settings::new();
    put(&mut settings, "connection", "id", name);
    put(&mut settings, "connection", "type", kind);
    settings
}

pub fn wired(name: &str) -> Settings {
    let mut settings = named(name, WIRED);
    settings.insert(WIRED.into(), Group::new());
    settings
}

/// A Wi-Fi network known by the bytes of its name.
fn wifi_named(ssid: &[u8], hidden: bool) -> Settings {
    let mut settings = named(&String::from_utf8_lossy(ssid), WIFI);
    put(&mut settings, WIFI, "ssid", ssid.to_vec());
    if hidden {
        put(&mut settings, WIFI, "hidden", true);
    }
    settings
}

/// The form for a company network that is not saved yet, and the form it
/// started from. Nothing is added until the person connects.
pub fn company_draft(ssid: &[u8], hidden: bool) -> (Form, Form) {
    let old = Form::read(&wifi_named(ssid, hidden), Kind::Wifi);
    let mut new = old.clone();
    new.security.auth = Auth::Company;
    (old, new)
}

/// The whole profile for that form.
pub fn company(ssid: &[u8], hidden: bool, old: &Form, new: &Form) -> Settings {
    let mut settings = wifi_named(ssid, hidden);
    apply(&mut settings, Kind::Wifi, old, new, true, "");
    settings
}

/// A network that does not announce its name.
pub fn hidden(name: &str, auth: Auth, password: &str) -> Settings {
    let mut settings = named(name, WIFI);
    put(&mut settings, WIFI, "ssid", name.as_bytes().to_vec());
    put(&mut settings, WIFI, "hidden", true);
    let key_mgmt = match auth {
        Auth::Wpa2 => "wpa-psk",
        Auth::Wpa3 => "sae",
        _ => return settings,
    };
    put(&mut settings, SECURITY, "key-mgmt", key_mgmt);
    put(&mut settings, SECURITY, "psk", password);
    settings
}

/// An access point of this computer's own that shares its connection.
pub fn hotspot(name: &str, password: &str) -> Settings {
    let mut settings = named(name, WIFI);
    put(&mut settings, "connection", "autoconnect", false);
    change_hotspot(&mut settings, name, password);
    put(&mut settings, WIFI, "mode", "ap");
    put(&mut settings, SECURITY, "key-mgmt", "wpa-psk");
    for (key, value) in [("proto", "rsn"), ("pairwise", "ccmp"), ("group", "ccmp")] {
        put(&mut settings, SECURITY, key, vec![value.to_owned()]);
    }
    put(&mut settings, "ipv4", "method", "shared");
    put(&mut settings, "ipv6", "method", "ignore");
    settings
}

/// An empty password keeps the saved one.
pub fn change_hotspot(settings: &mut Settings, name: &str, password: &str) {
    put(settings, WIFI, "ssid", name.as_bytes().to_vec());
    if !password.is_empty() {
        put(settings, SECURITY, "psk", password);
    }
}

pub fn ssid(settings: &Settings) -> String {
    let bytes: Vec<u8> = read(settings, WIFI, "ssid").unwrap_or_default();
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn text_of(settings: &Settings, group: &str, key: &str) -> Option<String> {
    read(settings, group, key)
}

pub fn last_used(settings: &Settings) -> u64 {
    read(settings, "connection", "timestamp").unwrap_or(0)
}

#[cfg(test)]
#[path = "profile_tests.rs"]
mod tests;
