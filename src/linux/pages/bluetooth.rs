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

/// What pairing needs from the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prompt {
    /// Both sides should show this number.
    Confirm { question: u64, number: String },
    /// The device has a code of its own.
    Enter { question: u64, digits: bool },
    /// To be typed on the device. Nothing to answer here.
    Show { code: String },
}

#[derive(Default)]
struct Talk {
    prompt: Option<Prompt>,
    /// Numbers the questions, so a late answer never reaches the next one.
    asked: u64,
    answer: Option<(u64, Option<String>)>,
    waker: Option<Waker>,
    /// The person or the page gave up.
    over: bool,
    /// Set while the service is pairing, to cancel it.
    pairing: Option<(Connection, String)>,
}

/// The dialogue between the page and the agent.
#[derive(Clone)]
struct Dialogue {
    talk: Arc<Mutex<Talk>>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Dialogue {
    fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self {
            talk: Arc::default(),
            wake: Arc::new(wake),
        }
    }

    fn talk(&self) -> MutexGuard<'_, Talk> {
        self.talk.lock().unwrap()
    }

    fn show(&self, code: String) {
        self.talk().prompt = Some(Prompt::Show { code });
        (self.wake)();
    }

    fn ask(&self, prompt: impl FnOnce(u64) -> Prompt) -> u64 {
        let question = {
            let mut talk = self.talk();
            talk.asked += 1;
            talk.answer = None;
            talk.prompt = Some(prompt(talk.asked));
            talk.asked
        };
        (self.wake)();
        question
    }

    /// `None` turns the question down.
    fn answer(&self, question: u64, answer: Option<String>) {
        let waker = {
            let mut talk = self.talk();
            if talk.asked != question || talk.answer.is_some() {
                return;
            }
            talk.answer = Some((question, answer));
            talk.prompt = None;
            talk.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
        (self.wake)();
    }

    fn poll(&self, question: u64, waker: &Waker) -> Poll<Option<String>> {
        let mut talk = self.talk();
        if talk.over || talk.asked != question {
            return Poll::Ready(None);
        }
        match &talk.answer {
            Some((_, answer)) => Poll::Ready(answer.clone()),
            None => {
                talk.waker = Some(waker.clone());
                Poll::Pending
            }
        }
    }

    /// Waits for the person without holding up the connection.
    async fn wait(&self, question: u64) -> Option<String> {
        let timer = self.clone();
        thread::spawn(move || {
            thread::sleep(ANSWER_TIME);
            timer.answer(question, None);
        });
        poll_fn(|context| self.poll(question, context.waker())).await
    }

    /// The service gave up on its question.
    fn withdraw(&self) {
        let asked = self.talk().asked;
        self.answer(asked, None);
        self.talk().prompt = None;
        (self.wake)();
    }

    /// Turns everything down and stops the pairing.
    fn abandon(&self) {
        let pairing = {
            let mut talk = self.talk();
            talk.over = true;
            talk.pairing.take()
        };
        self.withdraw();
        if let Some((bus, device)) = pairing {
            thread::spawn(move || call(&bus, &device, DEVICE, "CancelPairing", &()));
        }
    }
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum Refusal {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
}

fn rejected() -> Refusal {
    Refusal::Rejected("Not allowed".into())
}

/// Answers the service's questions while one device is paired.
struct Agent {
    device: String,
    /// Devices that were already paired.
    known: HashSet<String>,
    dialogue: Dialogue,
}

impl Agent {
    fn check(&self, device: &ObjectPath<'_>) -> Result<(), Refusal> {
        if device.as_str() == self.device && !self.dialogue.talk().over {
            Ok(())
        } else {
            Err(rejected())
        }
    }

    async fn code(&self, device: &ObjectPath<'_>, digits: bool) -> Result<String, Refusal> {
        self.check(device)?;
        let question = self
            .dialogue
            .ask(|question| Prompt::Enter { question, digits });
        self.dialogue.wait(question).await.ok_or_else(rejected)
    }
}

#[zbus::interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}

    async fn request_pin_code(&self, device: ObjectPath<'_>) -> Result<String, Refusal> {
        self.code(&device, false).await
    }

    fn display_pin_code(&self, device: ObjectPath<'_>, pincode: &str) -> Result<(), Refusal> {
        self.check(&device)?;
        self.dialogue.show(pincode.to_owned());
        Ok(())
    }

    async fn request_passkey(&self, device: ObjectPath<'_>) -> Result<u32, Refusal> {
        let code = self.code(&device, true).await?;
        passkey(&code).ok_or_else(rejected)
    }

    fn display_passkey(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
        _entered: u16,
    ) -> Result<(), Refusal> {
        self.check(&device)?;
        self.dialogue.show(format!("{passkey:06}"));
        Ok(())
    }

    async fn request_confirmation(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
    ) -> Result<(), Refusal> {
        self.check(&device)?;
        let number = format!("{passkey:06}");
        let question = self
            .dialogue
            .ask(|question| Prompt::Confirm { question, number });
        self.dialogue
            .wait(question)
            .await
            .map(drop)
            .ok_or_else(rejected)
    }

    /// The person already chose Pair for this device.
    fn request_authorization(&self, device: ObjectPath<'_>) -> Result<(), Refusal> {
        self.check(&device)
    }

    fn authorize_service(&self, device: ObjectPath<'_>, _uuid: &str) -> Result<(), Refusal> {
        if self.known.contains(device.as_str()) {
            return Ok(());
        }
        self.check(&device)
    }

    fn cancel(&self) {
        self.dialogue.withdraw();
    }
}

/// A passkey is at most six digits.
fn passkey(code: &str) -> Option<u32> {
    let code = code.trim();
    (!code.is_empty() && code.len() <= 6 && code.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| code.parse().ok())
        .flatten()
}

/// One pairing in progress. Dropping it cancels.
pub struct Pairing {
    dialogue: Dialogue,
    outcome: Outcome,
}

impl Pairing {
    /// `known` are the devices that are already paired.
    pub fn start(
        device: String,
        known: HashSet<String>,
        wake: impl Fn() + Clone + Send + Sync + 'static,
    ) -> Self {
        let dialogue = Dialogue::new(wake.clone());
        let agent = Agent {
            device,
            known,
            dialogue: dialogue.clone(),
        };
        let outcome = Outcome::of(wake, move || pair(agent));
        Self { dialogue, outcome }
    }

    pub fn prompt(&self) -> Option<Prompt> {
        self.dialogue.talk().prompt.clone()
    }

    pub fn answer(&self, question: u64, answer: Option<String>) {
        self.dialogue.answer(question, answer);
    }

    pub fn finished(&self) -> Option<Result<(), String>> {
        self.outcome.take()
    }
}

impl Drop for Pairing {
    fn drop(&mut self) {
        self.dialogue.abandon();
    }
}

fn pair(agent: Agent) -> Result<(), String> {
    let device = agent.device.clone();
    let dialogue = agent.dialogue.clone();
    // The service asks the agent of the connection that pairs.
    let register = || -> zbus::Result<Connection> {
        let bus = Builder::system()?
            .method_timeout(PAIR_TIME)
            .serve_at(AGENT_PATH, agent)?
            .build()?;
        let path = ObjectPath::try_from(AGENT_PATH)?;
        call(
            &bus,
            "/org/bluez",
            "org.bluez.AgentManager1",
            "RegisterAgent",
            &(path, "DisplayYesNo"),
        )?;
        Ok(bus)
    };
    let bus = register().map_err(|error| explain(&error))?;
    {
        let mut talk = dialogue.talk();
        if talk.over {
            return Ok(());
        }
        talk.pairing = Some((bus.clone(), device.clone()));
    }
    let paired = done(call(&bus, &device, DEVICE, "Pair", &()));
    let abandoned = {
        let mut talk = dialogue.talk();
        talk.pairing = None;
        talk.prompt = None;
        talk.over
    };
    paired.map_err(|error| explain(&error))?;
    if abandoned {
        return Ok(());
    }
    // A trusted device may reconnect by itself later.
    set(&bus, &device, DEVICE, "Trusted", true)
        .and_then(|()| done(call(&bus, &device, DEVICE, "Connect", &())))
        .map_err(|error| format!("Paired, but not connected. {}", explain(&error)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values<const N: usize>(pairs: [(&str, Value<'_>); N]) -> HashMap<String, OwnedValue> {
        pairs
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value.try_to_owned().unwrap()))
            .collect()
    }

    fn object(
        path: &str,
        interfaces: Vec<(&str, HashMap<String, OwnedValue>)>,
    ) -> (OwnedObjectPath, Interfaces) {
        let path = ObjectPath::try_from(path).unwrap().into();
        let interfaces = interfaces
            .into_iter()
            .map(|(name, values)| (name.to_owned(), values))
            .collect();
        (path, interfaces)
    }

    #[test]
    fn devices_of_the_first_adapter_are_read_and_sorted() {
        let objects = Objects::from([
            object(
                "/org/bluez/hci0",
                vec![(ADAPTER, values([("Powered", true.into())]))],
            ),
            object(
                "/org/bluez/hci1",
                vec![(ADAPTER, values([("Powered", false.into())]))],
            ),
            object(
                "/org/bluez/hci0/dev_B",
                vec![(
                    DEVICE,
                    values([("Alias", "11-22".into()), ("Paired", false.into())]),
                )],
            ),
            object(
                "/org/bluez/hci0/dev_A",
                vec![
                    (
                        DEVICE,
                        values([
                            ("Alias", "Buds".into()),
                            ("Name", "Buds".into()),
                            ("Icon", "audio-headset".into()),
                            ("Paired", true.into()),
                            ("Connected", true.into()),
                        ]),
                    ),
                    (BATTERY, values([("Percentage", 70u8.into())])),
                ],
            ),
            object("/org/bluez/hci1/dev_C", vec![(DEVICE, values([]))]),
        ]);
        let state = state(&objects, Some(Block::Software)).unwrap();
        assert_eq!(state.adapter.path, "/org/bluez/hci0");
        // A powered adapter is not blocked.
        assert_eq!(state.adapter.block, None);
        assert_eq!(state.devices.len(), 2);
        assert!(!state.devices[0].named);
        let buds = &state.devices[1];
        assert_eq!((buds.kind, buds.battery), ("Headset", Some(70)));
        assert!(buds.named && buds.paired && buds.connected);
        assert_eq!(super::state(&Objects::new(), None), None);
    }

    #[test]
    fn an_unpowered_adapter_says_why_it_is_blocked() {
        let adapter = |power: &str| {
            Objects::from([object(
                "/org/bluez/hci0",
                vec![(
                    ADAPTER,
                    values([("Powered", false.into()), ("PowerState", power.into())]),
                )],
            )])
        };
        let block = |power, radio| state(&adapter(power), radio).unwrap().adapter.block;
        assert_eq!(block("off", None), None);
        assert_eq!(block("off-blocked", None), Some(Block::Software));
        assert_eq!(block("off", Some(Block::Hardware)), Some(Block::Hardware));
    }

    #[test]
    fn errors_become_plain_sentences() {
        let says = |name, detail| sentence(name, detail);
        assert!(
            says("org.bluez.Error.Failed", "br-connection-page-timeout").contains("not answer")
        );
        assert!(says("org.bluez.Error.Failed", "Page Timeout").contains("not answer"));
        assert!(says("org.bluez.Error.ConnectionAttemptFailed", "").contains("not answer"));
        assert!(says("org.bluez.Error.AuthenticationFailed", "").contains("code"));
        assert!(says("org.bluez.Error.InProgress", "").contains("busy"));
        assert!(says("org.bluez.Error.Failed", "br-connection-busy").contains("busy"));
        assert!(
            says(
                "org.bluez.Error.Failed",
                "br-connection-profile-unavailable"
            )
            .contains("support")
        );
        assert!(says("", "").contains("try again"));
    }

    #[test]
    fn a_late_answer_never_reaches_the_next_question() {
        let dialogue = Dialogue::new(|| {});
        let waker = Waker::noop();
        let first = dialogue.ask(|question| Prompt::Enter {
            question,
            digits: true,
        });
        assert_eq!(dialogue.poll(first, waker), Poll::Pending);
        dialogue.answer(first, Some("1".into()));
        assert_eq!(dialogue.poll(first, waker), Poll::Ready(Some("1".into())));
        let second = dialogue.ask(|question| Prompt::Enter {
            question,
            digits: true,
        });
        dialogue.answer(first, Some("2".into()));
        assert_eq!(dialogue.poll(second, waker), Poll::Pending);
        dialogue.abandon();
        assert_eq!(dialogue.poll(second, waker), Poll::Ready(None));
        assert_eq!(dialogue.talk().prompt, None);
    }

    #[test]
    fn only_the_chosen_and_the_paired_devices_are_allowed() {
        let agent = Agent {
            device: "/a".into(),
            known: HashSet::from(["/b".to_owned()]),
            dialogue: Dialogue::new(|| {}),
        };
        let path = |path: &'static str| ObjectPath::try_from(path).unwrap();
        assert!(agent.authorize_service(path("/a"), "u").is_ok());
        assert!(agent.authorize_service(path("/b"), "u").is_ok());
        assert!(agent.authorize_service(path("/c"), "u").is_err());
        assert!(agent.request_authorization(path("/b")).is_err());
        agent.dialogue.abandon();
        assert!(agent.request_authorization(path("/a")).is_err());
    }

    #[test]
    fn a_passkey_is_at_most_six_digits() {
        assert_eq!(passkey(" 0042 "), Some(42));
        assert_eq!(passkey("1234567"), None);
        assert_eq!(passkey("12a"), None);
        assert_eq!(passkey(""), None);
    }

    #[test]
    fn radio_switches_are_read_for_bluetooth_only() {
        let root = std::env::temp_dir().join(format!("shellwiz-rfkill-{}", std::process::id()));
        let radio = |name: &str, kind: &str, soft: &str, hard: &str| {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            for (file, value) in [("type", kind), ("soft", soft), ("hard", hard)] {
                std::fs::write(dir.join(file), format!("{value}\n")).unwrap();
            }
        };
        radio("rfkill0", "wlan", "1", "1");
        radio("rfkill1", "bluetooth", "0", "0");
        assert_eq!(rfkill(&root), None);
        radio("rfkill1", "bluetooth", "1", "0");
        assert_eq!(rfkill(&root), Some(Block::Software));
        radio("rfkill1", "bluetooth", "1", "1");
        assert_eq!(rfkill(&root), Some(Block::Hardware));
        for name in ["rfkill0", "rfkill1"] {
            for file in ["type", "soft", "hard"] {
                std::fs::remove_file(root.join(name).join(file)).unwrap();
            }
            std::fs::remove_dir(root.join(name)).unwrap();
        }
        std::fs::remove_dir(root).unwrap();
    }
}
