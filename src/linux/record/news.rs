//! What the system says that ends a recording: the computer is about to sleep
//! or shut down, the screen is locked, or the person signs out.

use super::recorder::Event;
use crate::{control, record::Why};
use std::{os::fd::OwnedFd, sync::mpsc::Sender, thread};
use zbus::{
    MatchRule,
    blocking::{Connection, MessageIterator, Proxy},
    message::Type,
    zvariant::{self, OwnedObjectPath},
};

const LOGIN: &str = "org.freedesktop.login1";
const LOGIN_MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.gnome.SessionManager";
/// The names under which other desktops say that the screen is locked.
const SAVERS: [&str; 3] = [
    "org.cinnamon.ScreenSaver",
    "org.gnome.ScreenSaver",
    "org.freedesktop.ScreenSaver",
];

/// Every signal of this kind with the value `true` ends the recording.
fn on_signal(
    bus: &Connection,
    interface: &'static str,
    member: &'static str,
    why: Why,
    say: Sender<Event>,
) -> zbus::Result<()> {
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(interface)?
        .member(member)?
        .build();
    let signals = MessageIterator::for_match_rule(rule, bus, None)?;
    thread::spawn(move || {
        for signal in signals.map_while(Result::ok) {
            if signal.body().deserialize::<bool>() == Ok(true) {
                let _ = say.send(Event::Stop(why));
            }
        }
    });
    Ok(())
}

fn login(say: &Sender<Event>) -> zbus::Result<OwnedFd> {
    let bus = control::system_bus()?;
    let sleep = (LOGIN_MANAGER, "PrepareForSleep", Why::Sleep);
    let down = (LOGIN_MANAGER, "PrepareForShutdown", Why::Session);
    for (interface, member, why) in [sleep, down] {
        on_signal(&bus, interface, member, why, say.clone())?;
    }
    let why = "The recording is finished first";
    let reply = bus.call_method(
        Some(LOGIN),
        "/org/freedesktop/login1",
        Some(LOGIN_MANAGER),
        "Inhibit",
        &("sleep:shutdown", "Screen recording", why, "delay"),
    )?;
    let held: zvariant::OwnedFd = reply.body().deserialize()?;
    Ok(held.into())
}

/// The session manager asks before it signs anybody out.
fn session(bus: &Connection, say: Sender<Event>) -> zbus::Result<()> {
    let manager = Proxy::new(bus, SESSION, "/org/gnome/SessionManager", SESSION)?;
    let client: OwnedObjectPath = manager.call("RegisterClient", &("shellwiz-recording", ""))?;
    let private = "org.gnome.SessionManager.ClientPrivate";
    let client = Proxy::new(bus, SESSION, client, private)?;
    let signals = client.receive_all_signals()?;
    thread::spawn(move || {
        for signal in signals {
            let header = signal.header();
            let member = header.member().map(|name| name.as_str());
            if matches!(member, Some("QueryEndSession" | "EndSession" | "Stop")) {
                let _ = say.send(Event::Stop(Why::Session));
            }
            if matches!(member, Some("QueryEndSession" | "EndSession")) {
                let _ = client.call::<_, _, ()>("EndSessionResponse", &(true, ""));
            }
        }
    });
    Ok(())
}

/// Starts to listen. What is given back makes the computer wait with its sleep
/// until it is dropped. A system without one of these services records without
/// that reason to stop.
pub fn follow(say: Sender<Event>, other_desktop: bool) -> Option<OwnedFd> {
    let waits = login(&say)
        .inspect_err(|error| crate::log(&format!("Sleep is not seen coming: {error}")))
        .ok();
    // Our own window manager says itself when the screen is locked, and ends
    // with the session.
    if other_desktop {
        let Ok(bus) = Connection::session() else {
            return waits;
        };
        for saver in SAVERS {
            let heard = on_signal(&bus, saver, "ActiveChanged", Why::Locked, say.clone());
            if let Err(error) = heard {
                crate::log(&error.to_string());
            }
        }
        if let Err(error) = session(&bus, say) {
            crate::log(&format!("Signing out is not seen coming: {error}"));
        }
    }
    waits
}
