//! The calls to NetworkManager.

use super::*;

const CHANGED: &str = "The Wi-Fi network changed. Review the refreshed list and try again.";

pub(super) struct Nm(pub(super) Connection);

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

    pub(super) fn run(&self, request: Request) -> Update {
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

    pub(super) fn devices(&self) -> Result<Vec<(String, Kind, Props)>, WifiError> {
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

    pub(super) fn adapter(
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

    pub(super) fn nearby(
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

pub(super) fn path(text: &str) -> Result<ObjectPath<'_>, String> {
    ObjectPath::try_from(text).map_err(|_| CHANGED.into())
}

fn said(result: Result<(), String>, done: &str) -> String {
    result.map_or_else(|error| error, |()| done.into())
}
