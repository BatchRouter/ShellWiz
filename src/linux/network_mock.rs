//! A stand-in NetworkManager on a private bus, so that changes are only ever
//! tried against it. The names and addresses are made up.
use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};

use super::*;

const PASSWORD: &str = "correct horse";

/// Name, RsnFlags and strength of each access point, numbered from 1.
const POINTS: [(&str, u32, u8); 6] = [
    ("Studio", 0x100, 96),
    ("Studio", 0x100, 40),
    ("Guest", 0, 81),
    ("Library", 0x500, 63),
    ("Campus", 0x200, 55),
    ("", 0, 90),
];

#[derive(Default)]
struct World {
    radio_off: bool,
    denied: bool,
    scans: i64,
    /// The access point, profile and device state of the Wi-Fi card.
    point: usize,
    profile: usize,
    state: u32,
    reason: u32,
    /// Name and password of each saved profile, numbered from 1.
    profiles: Vec<Option<(String, Option<String>)>>,
}

type Shared = Arc<Mutex<World>>;

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.NetworkManager")]
enum Refused {
    #[zbus(error)]
    ZBus(zbus::Error),
    PermissionDenied(String),
}

fn at(kind: &str, number: usize) -> OwnedObjectPath {
    let path = match number {
        0 => "/".to_owned(),
        _ => format!("{ROOT}/{kind}/{number}"),
    };
    ObjectPath::try_from(path).unwrap().into()
}

fn numbered(path: &ObjectPath<'_>) -> usize {
    InterfaceId::of(path.as_str()).0 as usize
}

impl World {
    fn allow(&self) -> Result<(), Refused> {
        if self.denied {
            Err(Refused::PermissionDenied("not authorized".into()))
        } else {
            Ok(())
        }
    }

    fn activate(&mut self, profile: usize, point: usize) {
        let secured = POINTS[point - 1].1 != 0;
        let password = self.profiles[profile - 1]
            .as_ref()
            .and_then(|saved| saved.1.as_deref());
        (self.profile, self.point) = (profile, point);
        (self.state, self.reason) = if secured && password != Some(PASSWORD) {
            (NEED_AUTH, 7)
        } else {
            (ACTIVATED, 0)
        };
    }
}

struct Manager(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    fn activate_connection(
        &self,
        connection: ObjectPath<'_>,
        _device: ObjectPath<'_>,
        point: ObjectPath<'_>,
    ) -> Result<OwnedObjectPath, Refused> {
        let mut world = self.0.lock().unwrap();
        world.allow()?;
        world.activate(numbered(&connection), numbered(&point));
        Ok(at("ActiveConnection", world.profile))
    }

    fn add_and_activate_connection(
        &self,
        settings: Settings,
        _device: ObjectPath<'_>,
        point: ObjectPath<'_>,
    ) -> Result<(OwnedObjectPath, OwnedObjectPath), Refused> {
        let mut world = self.0.lock().unwrap();
        world.allow()?;
        let password = settings
            .get("802-11-wireless-security")
            .and_then(|security| get::<String>(security, "psk"));
        let name = POINTS[numbered(&point) - 1].0;
        world.profiles.push(Some((name.into(), password)));
        let number = world.profiles.len();
        world.activate(number, numbered(&point));
        Ok((at("Settings", number), at("ActiveConnection", number)))
    }

    #[zbus(property)]
    fn devices(&self) -> Vec<OwnedObjectPath> {
        vec![at("Devices", 1), at("Devices", 2)]
    }
    #[zbus(property)]
    fn state(&self) -> u32 {
        70
    }
    #[zbus(property)]
    fn connectivity(&self) -> u32 {
        4
    }
    #[zbus(property)]
    fn wireless_enabled(&self) -> bool {
        !self.0.lock().unwrap().radio_off
    }
    #[zbus(property)]
    fn wireless_hardware_enabled(&self) -> bool {
        true
    }
}

/// Device 1 is an unplugged Ethernet port, device 2 the Wi-Fi card.
struct Device(Shared, usize);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Device")]
impl Device {
    fn disconnect(&self) -> Result<(), Refused> {
        let mut world = self.0.lock().unwrap();
        world.allow()?;
        (world.state, world.point, world.profile) = (DISCONNECTED, 0, 0);
        Ok(())
    }
    #[zbus(property)]
    fn device_type(&self) -> u32 {
        self.1 as u32
    }
    #[zbus(property)]
    fn interface(&self) -> String {
        ["eth0", "wlan0"][self.1 - 1].into()
    }
    #[zbus(property)]
    fn state(&self) -> u32 {
        match self.1 {
            1 => UNAVAILABLE,
            _ => self.0.lock().unwrap().state,
        }
    }
    #[zbus(property)]
    fn state_reason(&self) -> (u32, u32) {
        let world = self.0.lock().unwrap();
        (world.state, world.reason)
    }
    #[zbus(property)]
    fn ip4_config(&self) -> OwnedObjectPath {
        let up = self.1 == 2 && self.0.lock().unwrap().state == ACTIVATED;
        at("IP4Config", usize::from(up))
    }
    #[zbus(property)]
    fn active_connection(&self) -> OwnedObjectPath {
        match self.1 {
            1 => at("ActiveConnection", 0),
            _ => at("ActiveConnection", self.0.lock().unwrap().profile),
        }
    }
}

struct Wireless(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
impl Wireless {
    fn request_scan(&self, _options: Props) -> Result<(), Refused> {
        let mut world = self.0.lock().unwrap();
        world.allow()?;
        world.scans += 1;
        Ok(())
    }
    #[zbus(property)]
    fn access_points(&self) -> Vec<OwnedObjectPath> {
        (1..=POINTS.len()).map(|n| at("AccessPoint", n)).collect()
    }
    #[zbus(property)]
    fn active_access_point(&self) -> OwnedObjectPath {
        at("AccessPoint", self.0.lock().unwrap().point)
    }
    #[zbus(property)]
    fn last_scan(&self) -> i64 {
        self.0.lock().unwrap().scans
    }
    #[zbus(property)]
    fn bitrate(&self) -> u32 {
        866_000
    }
}

struct Ip;

#[zbus::interface(name = "org.freedesktop.NetworkManager.IP4Config")]
impl Ip {
    #[zbus(property)]
    fn address_data(&self) -> Vec<HashMap<String, OwnedValue>> {
        let address = Value::from("192.0.2.12").try_into().unwrap();
        vec![HashMap::from([("address".to_owned(), address)])]
    }
    #[zbus(property)]
    fn gateway(&self) -> String {
        "192.0.2.1".into()
    }
}

struct Point(usize);

#[zbus::interface(name = "org.freedesktop.NetworkManager.AccessPoint")]
impl Point {
    #[zbus(property)]
    fn ssid(&self) -> Vec<u8> {
        POINTS[self.0].0.into()
    }
    #[zbus(property)]
    fn flags(&self) -> u32 {
        u32::from(POINTS[self.0].1 != 0)
    }
    #[zbus(property)]
    fn wpa_flags(&self) -> u32 {
        0
    }
    #[zbus(property)]
    fn rsn_flags(&self) -> u32 {
        POINTS[self.0].1
    }
    #[zbus(property)]
    fn strength(&self) -> u8 {
        POINTS[self.0].2
    }
}

struct Saved(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings")]
impl Saved {
    #[zbus(property)]
    fn connections(&self) -> Vec<OwnedObjectPath> {
        let world = self.0.lock().unwrap();
        (1..=world.profiles.len())
            .filter(|n| world.profiles[n - 1].is_some())
            .map(|n| at("Settings", n))
            .collect()
    }
}

struct Connected(Shared, usize);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl Connected {
    fn get_settings(&self) -> Result<Settings, Refused> {
        let world = self.0.lock().unwrap();
        let Some(Some((name, password))) = world.profiles.get(self.1 - 1) else {
            return Err(Refused::PermissionDenied("no such connection".into()));
        };
        let value = |value: Value| OwnedValue::try_from(value).unwrap();
        let mut settings = Settings::from([
            (
                "connection".into(),
                Props::from([("id".into(), value(name.as_str().into()))]),
            ),
            (
                "802-11-wireless".into(),
                Props::from([("ssid".into(), value(name.as_bytes().to_vec().into()))]),
            ),
        ]);
        if password.is_some() {
            settings.insert(
                "802-11-wireless-security".into(),
                Props::from([("key-mgmt".into(), value("wpa-psk".into()))]),
            );
        }
        Ok(settings)
    }
    fn delete(&self) {
        let mut world = self.0.lock().unwrap();
        world.profiles[self.1 - 1] = None;
        if world.profile == self.1 {
            (world.state, world.point, world.profile) = (DISCONNECTED, 0, 0);
        }
    }
}

struct Active(Shared, usize);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
impl Active {
    #[zbus(property)]
    fn state(&self) -> u32 {
        let world = self.0.lock().unwrap();
        match (world.profile == self.1, world.state) {
            (false, _) => 4,
            (true, ACTIVATED) => 2,
            _ => 1,
        }
    }
    #[zbus(property)]
    fn connection(&self) -> OwnedObjectPath {
        at("Settings", self.1)
    }
}

/// Puts the mock on a bus. "Studio" is saved and connected.
fn serve(address: &str) -> (Connection, Shared) {
    let world = Arc::new(Mutex::new(World {
        profiles: vec![Some(("Studio".into(), Some(PASSWORD.into())))],
        point: 1,
        profile: 1,
        state: ACTIVATED,
        ..World::default()
    }));
    let bus = Builder::address(address).unwrap().build().unwrap();
    let objects = bus.object_server();
    let shared = || world.clone();
    objects.at(ROOT, Manager(shared())).unwrap();
    objects.at(SETTINGS, Saved(shared())).unwrap();
    for n in 1..=2 {
        objects.at(at("Devices", n), Device(shared(), n)).unwrap();
    }
    objects.at(at("Devices", 2), Wireless(shared())).unwrap();
    objects.at(at("IP4Config", 1), Ip).unwrap();
    for n in 1..=POINTS.len() {
        objects.at(at("AccessPoint", n), Point(n - 1)).unwrap();
    }
    for n in 1..=8 {
        objects
            .at(at("Settings", n), Connected(shared(), n))
            .unwrap();
        objects
            .at(at("ActiveConnection", n), Active(shared(), n))
            .unwrap();
    }
    drop(objects);
    bus.request_name(SERVICE).unwrap();
    (bus, world)
}

struct Daemon(Child, String);

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `None` where there is no dbus-daemon to make a private bus with.
fn daemon() -> Option<Daemon> {
    let mut child = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address"])
        .stdout(Stdio::piped())
        .spawn()
        .ok()?;
    let mut address = String::new();
    BufReader::new(child.stdout.take()?)
        .read_line(&mut address)
        .ok()?;
    Some(Daemon(child, address.trim().to_owned()))
}

fn client(daemon: &Daemon) -> Nm {
    Nm(Builder::address(daemon.1.as_str())
        .unwrap()
        .method_timeout(Duration::from_secs(5))
        .build()
        .unwrap())
}

fn rows(update: &Update) -> &[Nearby] {
    update.snapshot.wifi.as_ref().ok().unwrap()[0]
        .networks
        .as_ref()
        .unwrap()
}

fn row<'a>(update: &'a Update, name: &str) -> &'a Nearby {
    rows(update).iter().find(|row| row.name == name).unwrap()
}

fn join(nm: &Nm, name: &str, password: Option<&str>) -> Update {
    let before = nm.run(Request::Read);
    let id = InterfaceId(2);
    let key = row(&before, name).key.clone();
    nm.run(match password {
        Some(password) => Request::Join(id, key, Secret(password.into())),
        None => Request::Connect(id, key),
    })
}

#[test]
fn reads_adapters_and_merged_networks() {
    let Some(daemon) = daemon() else { return };
    let (_bus, _world) = serve(&daemon.1);
    let update = client(&daemon).run(Request::Refresh);

    let adapters = update.snapshot.adapters.as_ref().ok().unwrap();
    assert_eq!(adapters[0].name, "Wi-Fi");
    assert_eq!(adapters[0].addresses, [Ipv4Addr::new(192, 0, 2, 12)]);
    assert_eq!(adapters[0].gateways, [Ipv4Addr::new(192, 0, 2, 1)]);
    assert_eq!(adapters[0].receive_speed, 866_000_000);
    assert_eq!(adapters[1].status, "Cable unplugged");

    assert!(
        update.snapshot.wifi.as_ref().ok().unwrap()[0]
            .scan_error
            .is_none()
    );
    let names: Vec<_> = rows(&update).iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Studio", "Guest", "Library", "Campus"]);
    assert_eq!(row(&update, "Studio").action(), WifiAction::Disconnect);
    assert_eq!(row(&update, "Guest").action(), WifiAction::Connect);
    assert_eq!(row(&update, "Library").action(), WifiAction::Password);
    assert_eq!(row(&update, "Campus").action(), WifiAction::WindowsSettings);
}

#[test]
fn connects_disconnects_and_forgets_a_wrong_password() {
    let Some(daemon) = daemon() else { return };
    let (_bus, world) = serve(&daemon.1);
    let nm = client(&daemon);
    let saved = || world.lock().unwrap().profiles.iter().flatten().count();

    let update = join(&nm, "Library", Some("not the password"));
    assert_eq!(update.message.unwrap(), "The password was not accepted.");
    assert_eq!(saved(), 1, "the failed profile is removed");

    let update = join(&nm, "Library", Some(PASSWORD));
    assert_eq!(update.message.as_deref(), Some("Wi-Fi connected."));
    assert!(row(&update, "Library").connected);
    assert!(row(&update, "Library").is_saved());

    let update = join(&nm, "Studio", None);
    assert_eq!(update.message.as_deref(), Some("Wi-Fi connected."));

    let key = row(&update, "Studio").key.clone();
    let update = nm.run(Request::Disconnect(InterfaceId(2), key));
    assert_eq!(update.message.as_deref(), Some("Wi-Fi disconnected."));
    assert!(rows(&update).iter().all(|row| !row.connected));

    let update = join(&nm, "Guest", None);
    assert_eq!(update.message.as_deref(), Some("Wi-Fi connected."));
    assert_eq!(saved(), 3);
}

#[test]
fn refusals_radio_off_and_a_missing_service_are_reported() {
    let Some(daemon) = daemon() else { return };
    let nm = client(&daemon);
    let update = nm.run(Request::Read);
    assert_eq!(
        update.snapshot.wifi.err(),
        Some(WifiError::ServiceUnavailable)
    );
    assert!(update.snapshot.adapters.is_err());

    let (_bus, world) = serve(&daemon.1);
    world.lock().unwrap().denied = true;
    let update = nm.run(Request::Refresh);
    let wifi = &update.snapshot.wifi.as_ref().ok().unwrap()[0];
    assert_eq!(wifi.scan_error, Some(WifiError::AccessDenied));
    let update = join(&nm, "Guest", None);
    assert_eq!(update.message.unwrap(), WifiError::AccessDenied.message());

    world.lock().unwrap().radio_off = true;
    let update = nm.run(Request::Read);
    assert_eq!(update.snapshot.wifi.err(), Some(WifiError::RadioOff));
}

/// For looking at the panel: point DBUS_SYSTEM_BUS_ADDRESS at the same bus.
#[test]
#[ignore = "serves the mock on SHELLWIZ_MOCK_BUS for a minute"]
fn serve_mock() {
    let Ok(address) = std::env::var("SHELLWIZ_MOCK_BUS") else {
        return;
    };
    let _served = serve(&address);
    thread::sleep(Duration::from_secs(60));
}
