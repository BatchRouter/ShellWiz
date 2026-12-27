//! Saved networks, radios and the hotspot, through NetworkManager on D-Bus.
use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use zbus::blocking::Connection;
use zbus::zvariant::{DynamicType, ObjectPath, OwnedObjectPath, OwnedValue, Value};

use crate::{
    control,
    pages::keep::{self, Undo},
};

#[path = "connections/addresses.rs"]
pub mod addresses;
#[path = "connections/profile.rs"]
pub mod profile;
#[cfg(test)]
#[path = "connections/tests.rs"]
mod tests;

use profile::{Form, Group, Kind, Settings, get};

const SERVICE: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop/NetworkManager";
const STORE: &str = "/org/freedesktop/NetworkManager/Settings";
const STORE_API: &str = "org.freedesktop.NetworkManager.Settings";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
/// The desktop's own switch for all radios, Cinnamon first.
const RFKILL: [(&str, &str); 2] = [
    (
        "org.cinnamon.SettingsDaemon.Rfkill",
        "/org/cinnamon/SettingsDaemon/Rfkill",
    ),
    (
        "org.gnome.SettingsDaemon.Rfkill",
        "/org/gnome/SettingsDaemon/Rfkill",
    ),
];
const EDITOR: &str = "nm-connection-editor";
/// NMDeviceWifiCapabilities: can be an access point.
const CAN_SHARE: u32 = 0x40;
const NEED_AUTH: u32 = 60;
const CONNECT_LIMIT: Duration = Duration::from_secs(30);

pub const MISSING: &str =
    "The network service is not running, so connections cannot be changed here.";
const FAILED: &str = "Could not connect. Check the name, the password and the signal.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub active: String,
    pub device: String,
}

#[derive(Clone, Debug)]
pub struct Saved {
    pub path: String,
    pub name: String,
    pub kind: Kind,
    pub link: Option<Link>,
    /// Seconds since 1970, or 0 if it never connected.
    pub used: u64,
}

#[derive(Clone, Debug)]
pub struct Radio {
    pub on: bool,
    /// A switch or key on the computer holds it off.
    pub locked: bool,
}

#[derive(Clone, Debug)]
pub struct Airplane {
    pub radio: Radio,
    /// Whether the desktop's switch, which covers every radio, is there.
    pub all: bool,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub device: String,
    pub can_share: bool,
    /// The network it is connected to now.
    pub connected: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Hotspot {
    pub path: String,
    pub name: String,
    pub link: Option<Link>,
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub wifi: Option<Radio>,
    pub airplane: Airplane,
    pub saved: Vec<Saved>,
    pub card: Option<Card>,
    pub hotspot: Option<Hotspot>,
    /// Whether the program for other connection types is installed.
    pub editor: bool,
}

/// What went wrong, in plain words.
fn said(error: zbus::Error) -> String {
    if control::missing(&error) {
        return MISSING.into();
    }
    match &error {
        zbus::Error::MethodError(name, ..) if name.ends_with(".PermissionDenied") => {
            "Nothing changed, because the system did not get permission.".into()
        }
        _ => control::refused(&error),
    }
}

fn path(text: &str) -> Result<ObjectPath<'_>, String> {
    ObjectPath::try_from(text).map_err(|_| "This connection is no longer there.".into())
}

/// Versions before 1.42 know name servers only as numbers.
fn knows_dns_data(version: &str) -> bool {
    let mut parts = version.split('.').map(|part| part.parse().unwrap_or(0));
    let version: (u32, u32) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    version >= (1, 42)
}

pub struct Nm(pub Connection);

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

    fn props(&self, path: &str, interface: &str) -> zbus::Result<Group> {
        control::properties(&self.0, SERVICE, path, interface)
    }

    fn paths(props: &Group, name: &str) -> Vec<String> {
        get::<Vec<OwnedObjectPath>>(props, name)
            .unwrap_or_default()
            .iter()
            .map(|path| path.as_str().to_owned())
            .collect()
    }

    fn settings(&self, path: &str) -> zbus::Result<Settings> {
        self.call(path, PROFILE, "GetSettings", &())
    }

    /// Profile path to the link that uses it now.
    fn links(&self, manager: &Group) -> HashMap<String, Link> {
        Self::paths(manager, "ActiveConnections")
            .into_iter()
            .filter_map(|active| {
                let props = self.props(&active, ACTIVE).ok()?;
                let profile = get::<OwnedObjectPath>(&props, "Connection")?;
                let device = Self::paths(&props, "Devices").into_iter().next()?;
                Some((profile.as_str().to_owned(), Link { active, device }))
            })
            .collect()
    }

    fn profiles(&self) -> zbus::Result<Vec<(String, Settings)>> {
        let store = self.props(STORE, STORE_API)?;
        Ok(Self::paths(&store, "Connections")
            .into_iter()
            // One can be removed while the list is read.
            .filter_map(|path| self.settings(&path).ok().map(|s| (path, s)))
            .collect())
    }

    pub fn read(&self, desktop: Option<Airplane>) -> Result<Snapshot, String> {
        let manager = self.props(ROOT, SERVICE).map_err(said)?;
        let yes = |name: &str| get::<bool>(&manager, name);
        let links = self.links(&manager);
        let mut saved = Vec::new();
        let mut hotspot = None;
        for (path, settings) in self.profiles().map_err(said)? {
            let Some(kind) = profile::listed(&settings) else {
                continue;
            };
            let link = links.get(&path).cloned();
            if kind == Kind::Hotspot && (hotspot.is_none() || link.is_some()) {
                hotspot = Some(Hotspot {
                    path: path.clone(),
                    name: profile::ssid(&settings),
                    link: link.clone(),
                });
            }
            saved.push(Saved {
                name: profile::text_of(&settings, "connection", "id").unwrap_or_default(),
                used: profile::last_used(&settings),
                path,
                kind,
                link,
            });
        }
        saved.sort_by_key(|s| (s.link.is_none(), u64::MAX - s.used, s.name.to_lowercase()));
        let card = Self::paths(&manager, "Devices")
            .into_iter()
            .find_map(|device| {
                let props = self.props(&device, DEVICE).ok()?;
                if get::<u32>(&props, "DeviceType") != Some(2) {
                    return None;
                }
                let wireless = self
                    .props(&device, "org.freedesktop.NetworkManager.Device.Wireless")
                    .ok()?;
                let capabilities = get::<u32>(&wireless, "WirelessCapabilities").unwrap_or(0);
                let connected = saved
                    .iter()
                    .find(|s| {
                        s.kind == Kind::Wifi && s.link.as_ref().is_some_and(|l| l.device == device)
                    })
                    .map(|s| s.name.clone());
                Some(Card {
                    device,
                    can_share: capabilities & CAN_SHARE != 0,
                    connected,
                })
            });
        let wifi = card.as_ref().map(|_| Radio {
            on: yes("WirelessEnabled").unwrap_or(false),
            locked: yes("WirelessHardwareEnabled") == Some(false),
        });
        let airplane = desktop.unwrap_or_else(|| Airplane {
            radio: Radio {
                on: yes("WirelessEnabled") == Some(false) && yes("WwanEnabled") != Some(true),
                locked: false,
            },
            all: false,
        });
        Ok(Snapshot {
            wifi,
            airplane,
            saved,
            card,
            hotspot,
            editor: false,
        })
    }

    fn set_property(&self, name: &str, value: bool) -> Result<(), String> {
        self.call::<_, ()>(
            ROOT,
            "org.freedesktop.DBus.Properties",
            "Set",
            &(SERVICE, name, Value::from(value)),
        )
        .map_err(said)
    }

    pub fn set_wifi(&self, on: bool) -> Result<(), String> {
        self.set_property("WirelessEnabled", on)
    }

    pub fn set_radios(&self, airplane: bool) -> Result<(), String> {
        self.set_property("WirelessEnabled", !airplane)?;
        let manager = self.props(ROOT, SERVICE).map_err(said)?;
        if manager.contains_key("WwanEnabled") {
            self.set_property("WwanEnabled", !airplane)?;
        }
        Ok(())
    }

    pub fn form(&self, path: &str) -> Result<(Form, Kind), String> {
        let settings = self.settings(path).map_err(said)?;
        let kind = profile::listed(&settings).ok_or("This connection cannot be changed here.")?;
        Ok((Form::read(&settings, kind), kind))
    }

    /// The saved secrets of one group. A group without any is not an error.
    fn secrets(&self, path: &str, group: &str) -> Result<Settings, String> {
        match self.call::<_, Settings>(path, PROFILE, "GetSecrets", &group) {
            Ok(secrets) => Ok(secrets),
            Err(zbus::Error::MethodError(name, ..))
                if ["NoSecrets", "SettingNotFound", "InvalidSetting"]
                    .iter()
                    .any(|end| name.ends_with(end)) =>
            {
                Ok(Settings::new())
            }
            Err(error) => Err(said(error)),
        }
    }

    /// Replaces the whole profile, so it starts from what is saved now and
    /// brings the secrets along.
    fn update(&self, path: &str, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let mut settings = self.settings(path).map_err(said)?;
        for group in [profile::SECURITY, profile::EAP] {
            if settings.contains_key(group) {
                profile::keep_secrets(&mut settings, self.secrets(path, group)?);
            }
        }
        change(&mut settings);
        let options: HashMap<&str, Value> = HashMap::new();
        // 1 writes it to disk.
        let done = self.call::<_, HashMap<String, OwnedValue>>(
            path,
            PROFILE,
            "Update2",
            &(&settings, 1u32, options),
        );
        match done {
            Ok(_) => Ok(()),
            Err(zbus::Error::MethodError(name, ..)) if name.ends_with(".UnknownMethod") => {
                self.call(path, PROFILE, "Update", &settings).map_err(said)
            }
            Err(error) => Err(said(error)),
        }
    }

    pub fn save(&self, path: &str, old: &Form, new: &Form, user: &str) -> Result<(), String> {
        let manager = self.props(ROOT, SERVICE).map_err(said)?;
        let modern = knows_dns_data(&get::<String>(&manager, "Version").unwrap_or_default());
        let kind = self.form(path)?.1;
        self.update(path, |settings| {
            profile::apply(settings, kind, old, new, modern, user);
        })
    }

    pub fn add(&self, settings: &Settings) -> Result<String, String> {
        let path: OwnedObjectPath = self
            .call(STORE, STORE_API, "AddConnection", settings)
            .map_err(said)?;
        Ok(path.as_str().to_owned())
    }

    pub fn forget(&self, profile: &str) -> Result<(), String> {
        self.call(profile, PROFILE, "Delete", &()).map_err(said)
    }

    /// Adds a new profile and connects it. A profile that never worked is
    /// removed; if that fails, its path comes back so the next try reuses it.
    pub fn join(
        &self,
        mut settings: Settings,
        left: Option<&str>,
        device: &str,
    ) -> Result<(), (String, Option<String>)> {
        let kept = |error| (error, left.map(str::to_owned));
        let old = left.and_then(|path| Some((path, self.settings(path).ok()?)));
        let profile = match old {
            Some((path, mut old)) => {
                // A profile keeps its identifier for life.
                if let Some(uuid) = old.get_mut("connection").and_then(|c| c.remove("uuid")) {
                    let connection = settings.entry("connection".into()).or_default();
                    connection.insert("uuid".into(), uuid);
                }
                self.update(path, |saved| *saved = settings).map_err(kept)?;
                path.to_owned()
            }
            None => self.add(&settings).map_err(|error| (error, None))?,
        };
        self.activate(&profile, device)
            .map_err(|error| match self.forget(&profile) {
                Ok(()) => (error, None),
                Err(_) => (format!("{error} It stays in the list."), Some(profile)),
            })
    }

    /// Connects a profile and waits for the result. `device` may be `/`.
    pub fn activate(&self, profile: &str, device: &str) -> Result<(), String> {
        let active: OwnedObjectPath = self
            .call(
                ROOT,
                SERVICE,
                "ActivateConnection",
                &(path(profile)?, path(device)?, path("/")?),
            )
            .map_err(said)?;
        let deadline = Instant::now() + CONNECT_LIMIT;
        loop {
            match self.props(active.as_str(), ACTIVE) {
                Ok(props) => match get::<u32>(&props, "State") {
                    Some(2) => return Ok(()),
                    Some(3 | 4) => return Err(FAILED.into()),
                    _ => {}
                },
                Err(_) => return Err(FAILED.into()),
            }
            // With the password just given, being asked for it means it was wrong.
            if let Ok(props) = self.props(device, DEVICE)
                && get::<u32>(&props, "State") == Some(NEED_AUTH)
                && get::<OwnedObjectPath>(&props, "ActiveConnection").is_some_and(|p| p == active)
            {
                return Err("The name or password was not accepted.".into());
            }
            if Instant::now() >= deadline {
                return Err("Still trying to connect.".into());
            }
            thread::sleep(Duration::from_millis(250));
        }
    }

    pub fn deactivate(&self, active: &str) -> Result<(), String> {
        self.call(ROOT, SERVICE, "DeactivateConnection", &path(active)?)
            .map_err(said)
    }

    /// Makes or changes the hotspot and turns it on.
    pub fn share(
        &self,
        existing: Option<&str>,
        device: &str,
        name: &str,
        password: &str,
    ) -> Result<(), String> {
        let spot = match existing {
            Some(spot) => {
                let settings = self.settings(spot).map_err(said)?;
                if profile::ssid(&settings) != name || !password.is_empty() {
                    self.update(spot, |s| profile::change_hotspot(s, name, password))?;
                }
                spot.to_owned()
            }
            None => self.add(&profile::hotspot(name, password))?,
        };
        self.activate(&spot, device).map_err(|error| {
            if error == FAILED {
                "The hotspot could not start. The adapter may be busy.".into()
            } else {
                error
            }
        })
    }
}

fn reading() -> Result<Nm, String> {
    control::system_bus().map(Nm).map_err(said)
}

/// For changes, which may wait for a password.
pub fn changing() -> Result<Nm, String> {
    control::asking_bus().map(Nm).map_err(said)
}

/// Turns Wi-Fi on or off. Someone at another computer may be cut off by it.
pub fn switch_wifi(on: bool) -> Result<(), String> {
    changing()?.set_wifi(on)?;
    if !on && keep::remote() {
        keep::start(Undo::new(
            "wifi",
            "Wi-Fi could not be turned on again.",
            || changing()?.set_wifi(true),
        ));
    }
    Ok(())
}

/// The same for airplane mode, which turns Wi-Fi off.
pub fn switch_airplane(on: bool) -> Result<(), String> {
    set_airplane(on)?;
    if on && keep::remote() {
        keep::start(Undo::new(
            "airplane mode",
            "Airplane mode could not be turned off again.",
            || set_airplane(false),
        ));
    }
    Ok(())
}

/// Whether saving changes where the connection is or whom it asks for names.
pub fn moves(old: &Form, new: &Form) -> bool {
    old.v4 != new.v4 || old.v6 != new.v6
}

/// The address and name server settings of a profile, as they are stored.
pub struct Addresses(Settings);

const ADDRESSES: [&str; 2] = ["ipv4", "ipv6"];

fn only_addresses(mut settings: Settings) -> Addresses {
    settings.retain(|group, _| ADDRESSES.contains(&group.as_str()));
    Addresses(settings)
}

/// Puts the old address groups back and leaves everything else as it is.
fn put_back(settings: &mut Settings, before: Addresses) {
    settings.retain(|group, _| !ADDRESSES.contains(&group.as_str()));
    settings.extend(before.0);
}

pub fn addresses_of(profile: &str) -> Result<Addresses, String> {
    reading()?
        .settings(profile)
        .map(only_addresses)
        .map_err(said)
}

/// Connects again with the saved settings. With `before`, asks whether they
/// stay, also when it failed, because the connection is then down.
pub fn use_now(profile: &str, device: &str, before: Option<Addresses>) -> Result<(), String> {
    let result = changing()?.activate(profile, device);
    if let Some(before) = before {
        let (profile, device) = (profile.to_owned(), device.to_owned());
        keep::start(Undo::new(
            "addresses",
            "The old address settings could not be put back.",
            move || {
                let network = changing()?;
                network.update(&profile, |settings| put_back(settings, before))?;
                network.activate(&profile, &device)
            },
        ));
    }
    result
}

/// The desktop's airplane switch, if its service is running.
fn desktop_airplane() -> Option<(Airplane, &'static str, &'static str)> {
    let bus = control::session_bus().ok()?;
    RFKILL.iter().find_map(|&(service, object)| {
        let props = control::properties(&bus, service, object, service).ok()?;
        if get::<bool>(&props, "HasAirplaneMode") == Some(false) {
            return None;
        }
        let airplane = Airplane {
            radio: Radio {
                on: get(&props, "AirplaneMode")?,
                locked: get(&props, "HardwareAirplaneMode").unwrap_or(false),
            },
            all: true,
        };
        Some((airplane, service, object))
    })
}

fn installed(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

pub fn read() -> Result<Snapshot, String> {
    let mut snapshot = reading()?.read(desktop_airplane().map(|found| found.0))?;
    snapshot.editor = installed(EDITOR);
    Ok(snapshot)
}

pub fn form(profile: &str) -> Result<(Form, Kind), String> {
    reading()?.form(profile)
}

pub fn save(profile: &str, old: &Form, new: &Form) -> Result<(), String> {
    let user = std::env::var("USER").unwrap_or_default();
    changing()?.save(profile, old, new, &user)
}

/// A file for a certificate or key. `None` when the person cancels.
pub fn pick_certificate() -> Result<Option<String>, String> {
    let picked = control::pick_file(
        "Choose a certificate or key",
        "Certificates and keys",
        &[
            "*.pem", "*.crt", "*.cer", "*.der", "*.key", "*.p12", "*.pfx",
        ],
    )?;
    Ok(picked.map(|path| path.display().to_string()))
}

pub fn set_airplane(on: bool) -> Result<(), String> {
    let Some((_, service, object)) = desktop_airplane() else {
        return changing()?.set_radios(on);
    };
    control::session_bus()
        .and_then(|bus| {
            bus.call_method(
                Some(service),
                object,
                Some("org.freedesktop.DBus.Properties"),
                "Set",
                &(service, "AirplaneMode", Value::from(on)),
            )
            .map(drop)
        })
        .map_err(said)
}

pub fn open_editor() -> Result<(), String> {
    let mut child = Command::new(EDITOR)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "The window for other connection types could not be opened.".to_owned())?;
    // Collects the finished process.
    thread::spawn(move || child.wait());
    Ok(())
}
