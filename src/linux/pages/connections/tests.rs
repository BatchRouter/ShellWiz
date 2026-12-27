//! A stand-in NetworkManager on a private bus. Names and addresses are made up.
use std::io::{BufRead, BufReader};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};

use zbus::blocking::connection::Builder;

use super::profile::{Auth, EAP, SECURITY, WIFI, hidden, owned, wired};
use super::*;

#[derive(Default)]
struct World {
    saved: Vec<Settings>,
    /// The last settings written, exactly as they arrived.
    written: Option<Settings>,
    refuse_secrets: bool,
    /// Profiles that were added and not yet removed, by number.
    added: Vec<usize>,
    adds: usize,
    fails: bool,
    keeps: bool,
}

type Shared = Arc<Mutex<World>>;

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.NetworkManager.Settings")]
enum Refused {
    #[zbus(error)]
    ZBus(zbus::Error),
    PermissionDenied(String),
}

fn copy(settings: &Settings) -> Settings {
    settings
        .iter()
        .map(|(name, group)| {
            let group = group
                .iter()
                .map(|(key, value)| (key.clone(), value.try_clone().unwrap()))
                .collect();
            (name.clone(), group)
        })
        .collect()
}

struct Profile(Shared, usize);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl Profile {
    /// Leaves out the secrets, as the real service does.
    fn get_settings(&self) -> Settings {
        let mut settings = copy(&self.0.lock().unwrap().saved[self.1]);
        if let Some(group) = settings.get_mut(SECURITY) {
            group.remove("psk");
        }
        if let Some(group) = settings.get_mut(EAP) {
            group.remove("password");
        }
        settings
    }

    fn get_secrets(&self, name: String) -> Result<Settings, Refused> {
        let world = self.0.lock().unwrap();
        if world.refuse_secrets {
            return Err(Refused::PermissionDenied("not authorized".into()));
        }
        let secrets = world.saved[self.1]
            .get(&name)
            .into_iter()
            .flatten()
            .filter(|(key, _)| ["psk", "password"].contains(&key.as_str()))
            .map(|(key, value)| (key.clone(), value.try_clone().unwrap()))
            .collect();
        Ok(Settings::from([(name, secrets)]))
    }

    fn delete(&self) -> Result<(), Refused> {
        let mut world = self.0.lock().unwrap();
        if world.keeps {
            return Err(Refused::PermissionDenied("not authorized".into()));
        }
        world.added.retain(|&number| number != self.1);
        Ok(())
    }

    fn update2(
        &self,
        settings: Settings,
        _flags: u32,
        _args: HashMap<String, OwnedValue>,
    ) -> HashMap<String, OwnedValue> {
        let mut world = self.0.lock().unwrap();
        world.written = Some(copy(&settings));
        world.saved[self.1] = settings;
        HashMap::new()
    }
}

struct Manager(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager")]
impl Manager {
    fn activate_connection(
        &self,
        _connection: ObjectPath<'_>,
        _device: ObjectPath<'_>,
        _specific: ObjectPath<'_>,
    ) -> OwnedObjectPath {
        ObjectPath::try_from(ACTIVATION).unwrap().into()
    }
    #[zbus(property)]
    fn version(&self) -> String {
        "1.46.0".into()
    }
    #[zbus(property)]
    fn devices(&self) -> Vec<OwnedObjectPath> {
        Vec::new()
    }
    #[zbus(property)]
    fn active_connections(&self) -> Vec<OwnedObjectPath> {
        Vec::new()
    }
}

const ACTIVATION: &str = "/org/freedesktop/NetworkManager/ActiveConnection/1";

struct Activation(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
impl Activation {
    #[zbus(property)]
    fn state(&self) -> u32 {
        if self.0.lock().unwrap().fails { 4 } else { 2 }
    }
}

fn at(number: usize) -> String {
    format!("{STORE}/{number}")
}

struct Store(Shared);

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings")]
impl Store {
    #[zbus(property)]
    fn connections(&self) -> Vec<OwnedObjectPath> {
        let added = self.0.lock().unwrap().added.clone();
        (0..3)
            .chain(added)
            .map(|n| ObjectPath::try_from(at(n)).unwrap().into())
            .collect()
    }

    fn add_connection(&self, settings: Settings) -> OwnedObjectPath {
        let mut world = self.0.lock().unwrap();
        let number = world.saved.len();
        world.saved.push(settings);
        world.added.push(number);
        world.adds += 1;
        ObjectPath::try_from(at(number)).unwrap().into()
    }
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

/// An office network with a secret and settings this page does not know, a
/// wired sign-in, and a port that containers made.
fn serve(address: &str) -> (Connection, Shared) {
    let mut office = hidden("Office", Auth::Wpa2, "kept-secret");
    let unknown = office.get_mut(WIFI).unwrap();
    unknown.insert("future-key".into(), owned(7u32));
    office.insert(
        "future-group".into(),
        Group::from([("x".into(), owned("y"))]),
    );
    let mut desk = wired("Desk");
    desk.insert(
        EAP.into(),
        Group::from([
            ("eap".into(), owned(vec!["peap".to_owned()])),
            ("identity".into(), owned("person")),
            ("password".into(), owned("wired-secret")),
        ]),
    );
    let mut port = wired("Port");
    port.get_mut("connection")
        .unwrap()
        .insert("interface-name".into(), owned("veth1"));
    let world = Arc::new(Mutex::new(World {
        saved: vec![office, desk, port],
        ..World::default()
    }));
    let bus = Builder::address(address).unwrap().build().unwrap();
    let objects = bus.object_server();
    objects.at(ROOT, Manager(world.clone())).unwrap();
    objects.at(STORE, Store(world.clone())).unwrap();
    objects.at(ACTIVATION, Activation(world.clone())).unwrap();
    for n in 0..8 {
        objects.at(at(n), Profile(world.clone(), n)).unwrap();
    }
    drop(objects);
    bus.request_name(SERVICE).unwrap();
    (bus, world)
}

fn client(daemon: &Daemon) -> Nm {
    let bus = Builder::address(daemon.1.as_str())
        .unwrap()
        .method_timeout(Duration::from_secs(5));
    Nm(bus.build().unwrap())
}

fn written(world: &Shared, group: &str, key: &str) -> Option<String> {
    let world = world.lock().unwrap();
    profile::text_of(world.written.as_ref()?, group, key)
}

#[test]
fn saving_keeps_secrets_and_unknown_keys() {
    let Some(daemon) = daemon() else { return };
    let (_bus, world) = serve(&daemon.1);
    let nm = client(&daemon);

    let snapshot = nm.read(None).unwrap();
    let names: Vec<_> = snapshot.saved.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Desk", "Office"], "the port is not listed");

    let (old, _) = nm.form(&at(0)).unwrap();
    let mut new = old.clone();
    new.name = "Office 2".into();
    nm.save(&at(0), &old, &new, "someone").unwrap();
    assert_eq!(written(&world, "connection", "id").unwrap(), "Office 2");
    assert_eq!(written(&world, SECURITY, "psk").unwrap(), "kept-secret");
    assert_eq!(written(&world, "future-group", "x").unwrap(), "y");
    let saved = world.lock().unwrap();
    let key = &saved.written.as_ref().unwrap()[WIFI]["future-key"];
    assert_eq!(u32::try_from(key.try_clone().unwrap()).unwrap(), 7);
    drop(saved);

    let (old, _) = nm.form(&at(1)).unwrap();
    let mut new = old.clone();
    new.automatic = false;
    nm.save(&at(1), &old, &new, "someone").unwrap();
    assert_eq!(written(&world, EAP, "password").unwrap(), "wired-secret");
}

#[test]
fn nothing_is_written_when_the_secrets_are_refused() {
    let Some(daemon) = daemon() else { return };
    let (_bus, world) = serve(&daemon.1);
    world.lock().unwrap().refuse_secrets = true;
    let nm = client(&daemon);
    let (old, _) = nm.form(&at(0)).unwrap();
    let mut new = old.clone();
    new.name = "Other".into();
    assert_eq!(
        nm.save(&at(0), &old, &new, "someone").unwrap_err(),
        "Nothing changed, because the system did not get permission."
    );
    assert!(world.lock().unwrap().written.is_none());
}

#[test]
fn a_missing_service_and_old_versions_are_recognised() {
    let Some(daemon) = daemon() else { return };
    assert_eq!(client(&daemon).read(None).unwrap_err(), MISSING);
    assert!(knows_dns_data("1.46.0") && knows_dns_data("2.0"));
    assert!(!knows_dns_data("1.36.6"));
}

#[test]
fn a_failed_sign_in_leaves_no_second_profile() {
    let Some(daemon) = daemon() else { return };
    let (_bus, world) = serve(&daemon.1);
    let nm = client(&daemon);
    let (old, mut new) = profile::company_draft(b"campus", false);
    new.security.identity = "person".into();
    new.security.password = "wrong-secret".into();
    let settings = || profile::company(b"campus", false, &old, &new);
    let left = || world.lock().unwrap().added.len();
    assert_eq!(left(), 0, "a draft adds nothing");

    world.lock().unwrap().fails = true;
    let (error, path) = nm.join(settings(), None, "/").unwrap_err();
    assert_eq!((error.as_str(), path, left()), (FAILED, None, 0));

    // It cannot be removed, so the next try changes it instead.
    world.lock().unwrap().keeps = true;
    let (_, path) = nm.join(settings(), None, "/").unwrap_err();
    assert_eq!(left(), 1);
    let (_, again) = nm.join(settings(), path.as_deref(), "/").unwrap_err();
    assert_eq!((again, left()), (path.clone(), 1));

    world.lock().unwrap().fails = false;
    nm.join(settings(), path.as_deref(), "/").unwrap();
    assert_eq!((left(), world.lock().unwrap().adds), (1, 2));
}

#[test]
fn a_company_network_without_any_certificate_is_not_trusted() {
    let (_, mut form) = profile::company_draft(b"campus", false);
    let security = &mut form.security;
    for (eap, risky) in [("peap", true), ("ttls", true), ("tls", false)] {
        security.eap = eap.into();
        assert_eq!(security.trusts_any(), risky, "{eap}");
    }
    security.eap = "peap".into();
    security.ca = "/etc/ssl/campus.pem".into();
    assert!(!security.trusts_any());

    // Another program may have chosen the certificates of the system.
    let mut settings = wired("Desk");
    let eap = Group::from([("eap".into(), owned(vec!["peap".to_owned()]))]);
    settings.insert(EAP.into(), eap);
    let risky = |settings: &Settings| {
        let form = profile::Form::read(settings, Kind::Wired);
        form.security.trusts_any()
    };
    assert!(risky(&settings));
    let eap = settings.get_mut(EAP).unwrap();
    eap.insert("system-ca-certs".into(), owned(true));
    assert!(!risky(&settings));
}

#[test]
fn only_the_address_groups_go_back() {
    let group = |name: &str| (name.to_owned(), profile::Group::new());
    let stored: Settings = ["connection", "ipv4"].into_iter().map(group).collect();
    let mut now: Settings = ["connection", "ipv4", "ipv6"]
        .into_iter()
        .map(group)
        .collect();
    put_back(&mut now, only_addresses(stored));
    let mut names: Vec<_> = now.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, ["connection", "ipv4"]);
}
