//! The login service of the system. It says when somebody asks to lock the
//! screen, and when the computer is about to sleep. For the second one it
//! waits a moment, so that nobody sees the apps when the computer wakes up.

use std::{
    os::fd::OwnedFd,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use smithay::reexports::calloop::channel::{self, Sender};
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, Proxy, fdo::DBusProxy},
    message::Type,
    zvariant::{self, OwnedObjectPath},
};

use crate::state::State;

const SERVICE: &str = "org.freedesktop.login1";
const PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said {
    Lock,
    Sleep,
    Awake,
}

#[derive(Default)]
pub struct Login {
    /// The screen may be locked at all.
    on: bool,
    /// The computer waits for the lock screen.
    waits: bool,
    pause: Arc<Pause>,
    listens: bool,
}

/// For as long as `held` is open, the computer waits with going to sleep.
#[derive(Default)]
struct Pause {
    wanted: AtomicBool,
    held: Mutex<Option<OwnedFd>>,
    bus: Mutex<Option<Connection>>,
}

impl Pause {
    fn hold(&self) {
        let bus = self.bus.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(bus) = bus.clone() else {
            return;
        };
        // The service may take its time, so nothing is kept closed meanwhile.
        match pause(&bus) {
            Ok(pause) => {
                let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
                if held.is_none() && self.wanted.load(Ordering::Acquire) {
                    *held = Some(pause);
                }
            }
            Err(error) => eprintln!("The computer does not wait for the lock screen: {error}"),
        }
    }

    fn end(&self) {
        *self.held.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

fn pause(bus: &Connection) -> zbus::Result<OwnedFd> {
    let why = "The screen is locked first";
    let pause: zvariant::OwnedFd = Proxy::new(bus, SERVICE, PATH, MANAGER)?
        .call("Inhibit", &("sleep", "Window manager", why, "delay"))?;
    Ok(pause.into())
}

fn session(bus: &Connection) -> zbus::Result<OwnedObjectPath> {
    let manager = Proxy::new(bus, SERVICE, PATH, MANAGER)?;
    match std::env::var("XDG_SESSION_ID") {
        Ok(id) if !id.is_empty() => manager.call("GetSession", &(id,)),
        _ => manager.call("GetSessionByPID", &(std::process::id(),)),
    }
}

fn listen(pause: &Pause, said: &Sender<Said>) -> zbus::Result<()> {
    let bus = Connection::system()?;
    let service = DBusProxy::new(&bus)?;
    let signals = || MatchRule::builder().msg_type(Type::Signal).sender(SERVICE);
    let sleep = signals()?.interface(MANAGER)?.member("PrepareForSleep")?;
    let messages = MessageIterator::from(&bus);
    service.add_match_rule(sleep.path(PATH)?.build())?;
    // Without a session of its own, such as in a test, only sleep is heard.
    match session(&bus) {
        Ok(own) => {
            let lock = signals()?.interface(SESSION)?.member("Lock")?;
            service.add_match_rule(lock.path(own)?.build())?;
        }
        Err(error) => eprintln!("Only this desktop locks the screen: {error}"),
    }
    *pause.bus.lock().unwrap_or_else(PoisonError::into_inner) = Some(bus.clone());
    if pause.wanted.load(Ordering::Acquire) {
        pause.hold();
    }
    for message in messages {
        let message = message?;
        let header = message.header();
        let heard = match header.member().map(|member| member.as_str()) {
            Some("Lock") => Said::Lock,
            Some("PrepareForSleep") if message.body().deserialize::<bool>()? => Said::Sleep,
            Some("PrepareForSleep") => Said::Awake,
            _ => continue,
        };
        if said.send(heard).is_err() {
            break;
        }
    }
    Ok(())
}

impl State {
    /// Whether the system may have the screen locked, and whether that also
    /// happens before the computer sleeps.
    pub fn set_locking(&mut self, on: bool, sleep: bool) {
        self.login.on = on;
        let sleep = on && sleep;
        let before = self.login.pause.wanted.swap(sleep, Ordering::AcqRel);
        if on && !self.login.listens {
            return self.listen_to_login();
        }
        if sleep && !before {
            let pause = self.login.pause.clone();
            thread::spawn(move || pause.hold());
        } else if !sleep {
            self.login.pause.end();
        }
    }

    fn listen_to_login(&mut self) {
        let (said, hears) = channel::channel();
        let added = self.handle.insert_source(hears, |event, _, state| {
            if let channel::Event::Msg(said) = event {
                state.hear_login(said);
            }
        });
        if let Err(error) = added {
            return eprintln!("The login service is not heard: {error}");
        }
        self.login.listens = true;
        let pause = self.login.pause.clone();
        thread::spawn(move || {
            if let Err(error) = listen(&pause, &said) {
                eprintln!("The login service is not heard: {error}");
            }
            pause.end();
        });
    }

    fn hear_login(&mut self, said: Said) {
        match said {
            Said::Lock if self.login.on => self.lock_screen(),
            Said::Lock => {}
            Said::Sleep if self.login.pause.wanted.load(Ordering::Acquire) => {
                self.login.waits = true;
                self.lock_screen();
            }
            Said::Sleep => {}
            Said::Awake => {
                self.login.waits = false;
                self.stay_awake();
                // The clock moved on, and the screens were off.
                self.retint();
                if self.login.pause.wanted.load(Ordering::Acquire) {
                    let pause = self.login.pause.clone();
                    thread::spawn(move || pause.hold());
                }
            }
        }
    }

    /// The apps are out of sight, or there is no lock screen to wait for.
    pub fn may_sleep(&mut self) {
        if std::mem::take(&mut self.login.waits) {
            self.login.pause.end();
        }
    }
}
