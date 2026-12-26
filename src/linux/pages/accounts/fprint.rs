//! The fingerprint reader, through `net.reactivated.Fprint`.
use crate::control;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedObjectPath;

const SERVICE: &str = "net.reactivated.Fprint";
const MANAGER: &str = "/net/reactivated/Fprint/Manager";
const DEVICE: &str = "net.reactivated.Fprint.Device";
/// Without a touch for this long, the reader is given back.
const PATIENCE: Duration = Duration::from_secs(60);
/// A page that was not drawn for this long was left.
const UNSEEN: Duration = Duration::from_secs(3);
/// The own account, to the service.
const ME: &str = "";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub device: OwnedObjectPath,
    /// Touches that adding a finger takes, when the reader says.
    pub stages: u32,
    pub swipe: bool,
    /// The service's names of the fingers that are saved.
    pub saved: Vec<String>,
}

fn sentence(error: &zbus::Error) -> String {
    let name = match error {
        zbus::Error::MethodError(name, _, _) => name.as_str(),
        _ => "",
    };
    let known = [
        ("AlreadyInUse", "Another program is using the reader."),
        (
            "PermissionDenied",
            "Nothing changed, because the system did not allow it.",
        ),
        (
            "AccessDenied",
            "Nothing changed, because the system did not allow it.",
        ),
        ("NoSuchDevice", "The fingerprint reader is gone."),
        ("PrintsNotDeleted", "The finger could not be removed."),
        (
            "UnknownMethod",
            "This reader can only remove all fingers at once, not one.",
        ),
    ];
    let found = known.iter().find(|(end, _)| name.ends_with(end));
    found
        .map_or("The fingerprint service did not answer.", |(_, text)| text)
        .into()
}

fn nothing_saved(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(name, _, _)
        if name.ends_with("NoEnrolledPrints"))
}

fn proxy<'a>(bus: &Connection, device: &OwnedObjectPath) -> Result<Proxy<'a>, String> {
    Proxy::new(bus, SERVICE, device.clone(), DEVICE).map_err(|error| sentence(&error))
}

/// `None` without a reader, or without the service.
fn read() -> Option<Result<Info, String>> {
    let bus = control::system_bus().ok()?;
    let reply = bus
        .call_method(
            Some(SERVICE),
            MANAGER,
            Some("net.reactivated.Fprint.Manager"),
            "GetDevices",
            &(),
        )
        .ok()?;
    let devices: Vec<OwnedObjectPath> = reply.body().deserialize().ok()?;
    let device = devices.into_iter().next()?;
    Some(details(&bus, device))
}

fn details(bus: &Connection, device: OwnedObjectPath) -> Result<Info, String> {
    let mut properties =
        control::properties(bus, SERVICE, &device, DEVICE).map_err(|error| sentence(&error))?;
    let stages = properties
        .remove("num-enroll-stages")
        .and_then(|value| i32::try_from(value).ok());
    let kind = properties
        .remove("scan-type")
        .and_then(|value| String::try_from(value).ok());
    let saved: zbus::Result<Vec<String>> = proxy(bus, &device)?.call("ListEnrolledFingers", &(ME,));
    let saved = match saved {
        Ok(saved) => saved,
        Err(error) if nothing_saved(&error) => Vec::new(),
        Err(error) => return Err(sentence(&error)),
    };
    Ok(Info {
        device,
        stages: stages.and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
        swipe: kind.as_deref() == Some("swipe"),
        saved,
    })
}

/// What one answer of the reader means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Passed,
    /// Try the same touch again.
    Again(&'static str),
    Done,
    Unknown,
    Failed(&'static str),
}

pub fn enroll_step(status: &str) -> Step {
    match status {
        "enroll-stage-passed" => Step::Passed,
        "enroll-completed" => Step::Done,
        "enroll-retry-scan" => Step::Again("That was not read. Touch it again."),
        "enroll-swipe-too-short" => Step::Again("That was too short. Swipe again."),
        "enroll-finger-not-centered" => Step::Again("Move it more to the middle."),
        "enroll-remove-and-retry" => Step::Again("Lift the finger and try again."),
        "enroll-duplicate" => Step::Failed("This finger is saved already."),
        "enroll-data-full" => Step::Failed("The reader has no room for more fingers."),
        "enroll-disconnected" => Step::Failed("The fingerprint reader is gone."),
        "enroll-failed" => Step::Failed("The finger could not be added."),
        _ => Step::Failed("The reader stopped with an error."),
    }
}

pub fn verify_step(status: &str) -> Step {
    match status {
        "verify-match" => Step::Done,
        "verify-no-match" => Step::Unknown,
        "verify-retry-scan" => Step::Again("That was not read. Touch it again."),
        "verify-swipe-too-short" => Step::Again("That was too short. Swipe again."),
        "verify-finger-not-centered" => Step::Again("Move it more to the middle."),
        "verify-remove-and-retry" => Step::Again("Lift the finger and try again."),
        "verify-disconnected" => Step::Failed("The fingerprint reader is gone."),
        _ => Step::Failed("The reader stopped with an error."),
    }
}

pub enum Signal {
    Status(String, bool),
    /// The finger the service wants for a test.
    Selected(String),
}

/// The reader as a task needs it, so that tasks can be tried without one.
pub trait Reader {
    fn claim(&mut self) -> Result<(), String>;
    fn call(&mut self, method: &str, finger: Option<&str>) -> Result<(), String>;
    fn signals(&mut self) -> &Receiver<Signal>;
    fn release(&mut self);
}

/// What the page and a running task tell each other.
pub struct Watch {
    pub stop: AtomicBool,
    seen: Mutex<Instant>,
    pub passed: AtomicU32,
    note: Mutex<Option<&'static str>>,
    wanted: Mutex<Option<String>>,
}

impl Default for Watch {
    fn default() -> Self {
        Self {
            stop: AtomicBool::new(false),
            seen: Mutex::new(Instant::now()),
            passed: AtomicU32::new(0),
            note: Mutex::new(None),
            wanted: Mutex::new(None),
        }
    }
}

fn held<T>(lock: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Watch {
    /// The page is still being looked at.
    pub fn seen(&self) {
        *held(&self.seen) = Instant::now();
    }

    pub fn note(&self) -> Option<&'static str> {
        *held(&self.note)
    }

    pub fn wanted(&self) -> Option<String> {
        held(&self.wanted).clone()
    }

    fn left(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || held(&self.seen).elapsed() > UNSEEN
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    Added,
    /// Which finger, when the service or the list says.
    Matched(Option<String>),
    NoMatch,
    Removed,
    Stopped,
}

/// Claims the reader for one task and always gives it back.
fn claimed<R: Reader, T>(
    reader: &mut R,
    work: impl FnOnce(&mut R) -> Result<T, String>,
) -> Result<T, String> {
    reader.claim()?;
    let result = work(reader);
    reader.release();
    result
}

/// Waits until the reader is done, or the page is left.
fn listen(reader: &mut impl Reader, watch: &Watch, step: fn(&str) -> Step) -> Result<Step, String> {
    let mut heard = Instant::now();
    loop {
        if watch.left() {
            return Ok(Step::Passed);
        }
        if heard.elapsed() > PATIENCE {
            return Err("Nobody touched the reader.".into());
        }
        let signal = reader.signals().recv_timeout(Duration::from_millis(100));
        let (status, done) = match signal {
            Ok(Signal::Status(status, done)) => (status, done),
            Ok(Signal::Selected(finger)) => {
                *held(&watch.wanted) = (finger != "any").then_some(finger);
                continue;
            }
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                return Err("The fingerprint service did not answer.".into());
            }
        };
        heard = Instant::now();
        match step(&status) {
            Step::Passed => {
                watch.passed.fetch_add(1, Ordering::Relaxed);
                *held(&watch.note) = None;
            }
            Step::Again(why) => *held(&watch.note) = Some(why),
            Step::Failed(why) => return Err(why.into()),
            end => return Ok(end),
        }
        if done {
            return Err("The reader stopped with an error.".into());
        }
    }
}

pub fn enroll(reader: &mut impl Reader, watch: &Watch, finger: &str) -> Result<End, String> {
    claimed(reader, |reader| {
        reader.call("EnrollStart", Some(finger))?;
        let end = listen(reader, watch, enroll_step);
        let _ = reader.call("EnrollStop", None);
        end.map(|step| match step {
            Step::Done => End::Added,
            _ => End::Stopped,
        })
    })
}

/// Touch any finger. `saved` are the ones that are there.
pub fn verify(reader: &mut impl Reader, watch: &Watch, saved: &[String]) -> Result<End, String> {
    claimed(reader, |reader| {
        reader.call("VerifyStart", Some("any"))?;
        let end = listen(reader, watch, verify_step);
        let _ = reader.call("VerifyStop", None);
        end.map(|step| match step {
            Step::Done => {
                let only = (saved.len() == 1).then(|| saved[0].clone());
                End::Matched(watch.wanted().or(only))
            }
            Step::Unknown => End::NoMatch,
            _ => End::Stopped,
        })
    })
}

pub fn remove(reader: &mut impl Reader, finger: &str) -> Result<End, String> {
    claimed(reader, |reader| {
        reader.call("DeleteEnrolledFinger", Some(finger))?;
        Ok(End::Removed)
    })
}

/// The real reader, on a connection of its own. Closing it also gives the
/// reader back, should this program be in the middle of something.
pub struct Bus {
    bus: Connection,
    proxy: Proxy<'static>,
    signals: Receiver<Signal>,
}

impl Bus {
    pub fn open(device: &OwnedObjectPath) -> Result<Self, String> {
        let bus = control::asking_bus().map_err(|error| sentence(&error))?;
        let proxy = proxy(&bus, device)?;
        // Listening starts before anything is asked, so no answer is missed.
        let heard = proxy
            .receive_all_signals()
            .map_err(|error| sentence(&error))?;
        let (send, signals) = channel();
        std::thread::spawn(move || {
            for message in heard {
                let header = message.header();
                let body = message.body();
                let signal = match header.member().map(|name| name.as_str()) {
                    Some("EnrollStatus" | "VerifyStatus") => body
                        .deserialize()
                        .ok()
                        .map(|(status, done)| Signal::Status(status, done)),
                    Some("VerifyFingerSelected") => body.deserialize().ok().map(Signal::Selected),
                    _ => None,
                };
                if let Some(signal) = signal
                    && send.send(signal).is_err()
                {
                    break;
                }
            }
        });
        Ok(Self {
            bus,
            proxy,
            signals,
        })
    }
}

impl Reader for Bus {
    fn claim(&mut self) -> Result<(), String> {
        let claimed: zbus::Result<()> = self.proxy.call("Claim", &(ME,));
        claimed.map_err(|error| sentence(&error))
    }

    fn call(&mut self, method: &str, finger: Option<&str>) -> Result<(), String> {
        let done: zbus::Result<()> = match finger {
            Some(finger) => self.proxy.call(method, &(finger,)),
            None => self.proxy.call(method, &()),
        };
        done.map_err(|error| sentence(&error))
    }

    fn signals(&mut self) -> &Receiver<Signal> {
        &self.signals
    }

    fn release(&mut self) {
        let _: zbus::Result<()> = self.proxy.call("Release", &());
    }
}

/// Also ends the thread that listens, after a claim that failed too.
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.bus.clone().close();
    }
}

/// The reader, and where the system takes a fingerprint.
pub fn look() -> (Option<Result<Info, String>>, &'static str) {
    (read(), used_in(Path::new("/etc/pam.d")))
}

/// Where the system says how it checks who somebody is. Only read.
const SHARED: [&str; 3] = ["common-auth", "system-auth", "password-auth"];
const DOORS: [&str; 6] = [
    "login",
    "lightdm",
    "gdm-fingerprint",
    "gdm-password",
    "sddm",
    "cinnamon-screensaver",
];

/// One sentence about where a fingerprint counts on this computer.
pub fn used_in(folder: &Path) -> &'static str {
    let asks = |name: &str| {
        std::fs::read_to_string(folder.join(name)).is_ok_and(|text| {
            text.lines().any(|line| {
                let line = line.split('#').next().unwrap_or_default();
                line.contains("pam_fprintd")
            })
        })
    };
    if SHARED.into_iter().any(asks) {
        "Where this computer asks for your password, also to sign in and unlock, it takes a \
         fingerprint too."
    } else if DOORS.into_iter().any(asks) {
        "This computer takes a fingerprint for signing in or unlocking in some places only."
    } else {
        "This computer is not set up to use a fingerprint for signing in or unlocking."
    }
}

#[cfg(test)]
#[path = "fprint_tests.rs"]
mod tests;
