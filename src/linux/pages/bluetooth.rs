//! The Bluetooth service of the system, BlueZ.
use crate::control;
use std::collections::{HashMap, HashSet};
use std::future::poll_fn;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Poll, Waker};
use std::thread;
use std::time::{Duration, Instant};
use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

#[path = "bluetooth/pairing.rs"]
mod pairing;
pub use pairing::{Pairing, Prompt};

/// The page connects devices and sets what others see of this computer.
pub const CONNECTS: bool = true;
pub const HAS_COMPUTER: bool = true;
/// What search can find on this page.
pub const ROWS: &[&str] = &["Use Bluetooth", "Visible to other devices"];

/// Nothing on this system is left to a page elsewhere.
pub fn open_page() -> Result<(), String> {
    Ok(())
}

const SERVICE: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const AGENT_PATH: &str = "/org/shellwiz/bluetooth_agent";
/// How long a search for new devices lasts.
const SEARCH_TIME: Duration = Duration::from_secs(60);
/// A search stops when the page has not been drawn for this long.
const UNSEEN_TIME: Duration = Duration::from_secs(8);
/// A question nobody answers is turned down after this long.
const ANSWER_TIME: Duration = Duration::from_secs(60);
/// Pairing waits for the person and for the device.
const PAIR_TIME: Duration = Duration::from_secs(120);

const NO_SERVICE: &str = "This system has no Bluetooth service.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    /// A switch or key of the computer. Software cannot lift it.
    Hardware,
    /// Airplane mode and the like.
    Software,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub path: String,
    pub powered: bool,
    pub block: Option<Block>,
    /// The name other devices see.
    pub name: String,
    pub visible: bool,
    /// How long it stays visible, in seconds. 0 is until turned off.
    pub visible_for: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub path: String,
    pub name: String,
    /// Without a name of its own, `name` is only an address.
    pub named: bool,
    pub kind: &'static str,
    pub paired: bool,
    pub connected: bool,
    pub battery: Option<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub adapter: Adapter,
    pub devices: Vec<Device>,
}

type Interfaces = HashMap<String, HashMap<String, OwnedValue>>;
type Objects = HashMap<OwnedObjectPath, Interfaces>;

pub fn read() -> Result<State, String> {
    let objects = control::system_bus()
        .and_then(|bus| objects(&bus))
        .map_err(|_| NO_SERVICE.to_owned())?;
    let block = rfkill(Path::new("/sys/class/rfkill"));
    state(&objects, block).ok_or_else(|| {
        // Some computers remove the whole adapter while it is blocked.
        block
            .map_or("This computer has no Bluetooth adapter.", block_text)
            .to_owned()
    })
}

fn objects(bus: &Connection) -> zbus::Result<Objects> {
    bus.call_method(
        Some(SERVICE),
        "/",
        Some("org.freedesktop.DBus.ObjectManager"),
        "GetManagedObjects",
        &(),
    )?
    .body()
    .deserialize()
}

pub fn block_text(block: Block) -> &'static str {
    match block {
        Block::Hardware => {
            "Bluetooth is turned off by a switch or key on this computer. Use it to turn Bluetooth back on."
        }
        Block::Software => {
            "Bluetooth is blocked, for example by airplane mode. Turn that off to use Bluetooth."
        }
    }
}

/// What the radio switches of the computer say about Bluetooth.
fn rfkill(root: &Path) -> Option<Block> {
    let mut block = None;
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let is = |name: &str, wanted: &str| {
            std::fs::read_to_string(entry.path().join(name)).is_ok_and(|text| text.trim() == wanted)
        };
        if !is("type", "bluetooth") {
            continue;
        }
        if is("hard", "1") {
            return Some(Block::Hardware);
        }
        if is("soft", "1") {
            block = Some(Block::Software);
        }
    }
    block
}

fn text(values: &HashMap<String, OwnedValue>, name: &str) -> Option<String> {
    values.get(name)?.downcast_ref::<String>().ok()
}

fn yes(values: &HashMap<String, OwnedValue>, name: &str) -> bool {
    values
        .get(name)
        .and_then(|value| value.downcast_ref::<bool>().ok())
        .unwrap_or(false)
}

/// The first adapter and its devices. `block` is what rfkill says.
fn state(objects: &Objects, block: Option<Block>) -> Option<State> {
    let (path, values) = objects
        .iter()
        .filter_map(|(path, interfaces)| Some((path.as_str(), interfaces.get(ADAPTER)?)))
        .min_by_key(|(path, _)| *path)?;
    let powered = yes(values, "Powered");
    let blocked = text(values, "PowerState").is_some_and(|state| state == "off-blocked");
    let adapter = Adapter {
        path: path.to_owned(),
        powered,
        name: text(values, "Alias").unwrap_or_default(),
        visible: yes(values, "Discoverable"),
        visible_for: values
            .get("DiscoverableTimeout")
            .and_then(|value| value.downcast_ref::<u32>().ok())
            .unwrap_or_default(),
        // A working adapter wins over another radio's switch.
        block: (!powered)
            .then(|| block.or(blocked.then_some(Block::Software)))
            .flatten(),
    };
    let prefix = format!("{path}/");
    let mut devices: Vec<_> = objects
        .iter()
        .filter(|(path, _)| path.as_str().starts_with(&prefix))
        .filter_map(|(path, interfaces)| device(path.as_str(), interfaces))
        .collect();
    devices.sort_by_cached_key(|device| (device.name.to_lowercase(), device.path.clone()));
    Some(State { adapter, devices })
}

fn device(path: &str, interfaces: &Interfaces) -> Option<Device> {
    let values = interfaces.get(DEVICE)?;
    Some(Device {
        path: path.to_owned(),
        name: text(values, "Alias")
            .or_else(|| text(values, "Name"))
            .unwrap_or_else(|| "Unnamed device".into()),
        named: text(values, "Name").is_some(),
        kind: kind(&text(values, "Icon").unwrap_or_default()),
        paired: yes(values, "Paired"),
        connected: yes(values, "Connected"),
        battery: interfaces
            .get(BATTERY)
            .and_then(|battery| battery.get("Percentage"))
            .and_then(|value| value.downcast_ref::<u8>().ok()),
    })
}

/// The service names a device's kind with an icon name.
fn kind(icon: &str) -> &'static str {
    match icon {
        "audio-headset" => "Headset",
        "audio-headphones" => "Headphones",
        "audio-card" => "Speaker or audio device",
        "input-mouse" => "Mouse",
        "input-keyboard" => "Keyboard",
        "input-gaming" => "Game controller",
        "input-tablet" => "Drawing tablet",
        "phone" => "Phone",
        "computer" => "Computer",
        "camera-photo" | "camera-video" => "Camera",
        "printer" => "Printer",
        "video-display" => "Screen",
        "multimedia-player" => "Music player",
        _ => "Device",
    }
}

/// Why the service did not do something, in plain words.
fn explain(error: &zbus::Error) -> String {
    let (name, detail) = match error {
        zbus::Error::MethodError(name, detail, _) => {
            (name.as_str(), detail.as_deref().unwrap_or_default())
        }
        zbus::Error::InputOutput(error) if error.kind() == std::io::ErrorKind::TimedOut => {
            ("org.freedesktop.DBus.Error.NoReply", "")
        }
        _ => ("", ""),
    };
    if name.ends_with("AccessDenied") || name.ends_with("NotAuthorized") {
        return control::refused(error);
    }
    sentence(name, detail).to_owned()
}

fn sentence(name: &str, detail: &str) -> &'static str {
    let name = name.rsplit('.').next().unwrap_or_default();
    let detail = detail.to_ascii_lowercase();
    let says = |part: &str| detail.contains(part);
    if says("page-timeout") || says("page timeout") || says("host is down") {
        return "The device did not answer. Check that it is turned on and near the computer.";
    }
    match name {
        "ConnectionAttemptFailed" | "NoReply" => {
            "The device did not answer. Check that it is turned on and near the computer."
        }
        "AuthenticationFailed" => "Pairing failed. Check the code and try again.",
        "AuthenticationRejected" | "AuthenticationCanceled" => "Pairing was cancelled.",
        "AuthenticationTimeout" => "Pairing took too long. Try again.",
        "InProgress" => "Bluetooth is still busy with the last request. Try again in a moment.",
        "NotReady" => "Bluetooth is off.",
        "Blocked" => block_text(Block::Software),
        "DoesNotExist" | "UnknownObject" | "UnknownMethod" => {
            "The device is gone. Search for it again."
        }
        _ if says("busy") || says("in progress") => {
            "Bluetooth is still busy with the last request. Try again in a moment."
        }
        _ if says("profile-unavailable") || says("protocol not available") => {
            "This computer is missing support for this kind of device. For audio, install Bluetooth sound support."
        }
        _ => "Bluetooth could not do that. Check the device and try again.",
    }
}

/// Some refusals mean the wanted state is already there.
fn done(result: zbus::Result<()>) -> zbus::Result<()> {
    match result {
        Err(zbus::Error::MethodError(name, _, _))
            if name.ends_with(".AlreadyConnected") || name.ends_with(".AlreadyExists") =>
        {
            Ok(())
        }
        result => result,
    }
}

fn call<B>(
    bus: &Connection,
    path: &str,
    interface: &str,
    method: &str,
    body: &B,
) -> zbus::Result<()>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    bus.call_method(Some(SERVICE), path, Some(interface), method, body)
        .map(drop)
}

fn set(
    bus: &Connection,
    path: &str,
    interface: &str,
    name: &str,
    value: impl Into<Value<'static>>,
) -> zbus::Result<()> {
    let body = (interface, name, value.into());
    call(bus, path, "org.freedesktop.DBus.Properties", "Set", &body)
}

fn change(work: impl FnOnce(&Connection) -> zbus::Result<()>) -> Result<(), String> {
    control::asking_bus()
        .and_then(|bus| done(work(&bus)))
        .map_err(|error| explain(&error))
}

pub fn set_power(adapter: &str, on: bool) -> Result<(), String> {
    change(|bus| set(bus, adapter, ADAPTER, "Powered", on))
}

pub fn set_visible(adapter: &str, on: bool) -> Result<(), String> {
    change(|bus| set(bus, adapter, ADAPTER, "Discoverable", on))
}

pub fn set_visible_for(adapter: &str, seconds: u32) -> Result<(), String> {
    change(|bus| set(bus, adapter, ADAPTER, "DiscoverableTimeout", seconds))
}

/// An empty name brings back the computer's own.
pub fn set_name(adapter: &str, name: &str) -> Result<(), String> {
    let name = name.trim().to_owned();
    change(|bus| set(bus, adapter, ADAPTER, "Alias", name))
}

pub fn connect(device: &str) -> Result<(), String> {
    change(|bus| call(bus, device, DEVICE, "Connect", &()))
}

pub fn disconnect(device: &str) -> Result<(), String> {
    change(|bus| call(bus, device, DEVICE, "Disconnect", &()))
}

pub fn remove(adapter: &str, device: &str) -> Result<(), String> {
    change(|bus| {
        let device = ObjectPath::try_from(device)?;
        call(bus, adapter, ADAPTER, "RemoveDevice", &(device,))
    })
}

/// What a background task reports when it ends.
struct Outcome(Receiver<Result<(), String>>);

impl Outcome {
    fn of(
        wake: impl Fn() + Send + 'static,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> Self {
        let (sender, result) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(work());
            wake();
        });
        Self(result)
    }

    fn take(&self) -> Option<Result<(), String>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("Bluetooth stopped answering.".into())),
        }
    }
}

/// A running search for new devices. Dropping it stops the search.
pub struct Search {
    stop: Arc<AtomicBool>,
    seen: Arc<Mutex<Instant>>,
    outcome: Outcome,
}

impl Search {
    pub fn start(adapter: String, wake: impl Fn() + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(Mutex::new(Instant::now()));
        let (stopped, last) = (stop.clone(), seen.clone());
        let outcome = Outcome::of(wake, move || {
            // The service also stops the search when this connection closes.
            let bus = control::asking_bus().map_err(|error| explain(&error))?;
            call(&bus, &adapter, ADAPTER, "StartDiscovery", &())
                .map_err(|error| explain(&error))?;
            let started = Instant::now();
            while !stopped.load(Ordering::Relaxed)
                && started.elapsed() < SEARCH_TIME
                && last.lock().unwrap().elapsed() < UNSEEN_TIME
            {
                thread::sleep(Duration::from_millis(100));
            }
            let _ = call(&bus, &adapter, ADAPTER, "StopDiscovery", &());
            Ok(())
        });
        Self {
            stop,
            seen,
            outcome,
        }
    }

    /// The page is still being looked at.
    pub fn keep(&self) {
        *self.seen.lock().unwrap() = Instant::now();
    }

    pub fn finished(&self) -> Option<Result<(), String>> {
        self.outcome.take()
    }
}

impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
#[path = "bluetooth/tests.rs"]
mod tests;
#[cfg(test)]
use pairing::*;
