//! ShellWiz as the whole desktop, chosen on the login screen.
//!
//! The session manager starts the window manager and ShellWiz, keeps both
//! running and handles sign-out. See `packaging/linux`.
use crate::{bars, native};
use std::sync::{
    Once,
    atomic::{AtomicBool, Ordering},
};
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::OwnedObjectPath,
};

const MANAGER: &str = "org.gnome.SessionManager";
const STARTUP_ID: &str = "DESKTOP_AUTOSTART_ID";

static OWN: AtomicBool = AtomicBool::new(false);
static ENDING: AtomicBool = AtomicBool::new(false);

/// Marks this process as the taskbar of its own session.
pub fn join() {
    OWN.store(true, Ordering::Release);
}

/// Without ShellWiz there would be no taskbar at all, so leaving means
/// signing out.
pub fn own() -> bool {
    OWN.load(Ordering::Acquire)
}

/// The session manager asked every app to close.
pub fn ending() -> bool {
    ENDING.load(Ordering::Acquire)
}

/// Tells the session manager that apps can start now. Called after the first
/// frame, when tray icons have a place to go.
pub fn ready() {
    static READY: Once = Once::new();
    if own() {
        READY.call_once(|| {
            std::thread::spawn(|| {
                if let Err(error) = follow() {
                    crate::log(&format!("Session manager: {error}"));
                }
            });
        });
    }
}

fn follow() -> zbus::Result<()> {
    let bus = Connection::session()?;
    let manager = Proxy::new(&bus, MANAGER, "/org/gnome/SessionManager", MANAGER)?;
    let startup = std::env::var(STARTUP_ID).unwrap_or_default();
    let client: OwnedObjectPath = manager.call("RegisterClient", &("shellwiz", startup))?;
    let client = Proxy::new(
        &bus,
        MANAGER,
        client,
        "org.gnome.SessionManager.ClientPrivate",
    )?;
    for signal in client.receive_all_signals()? {
        match signal.header().member().map(|name| name.as_str()) {
            Some("QueryEndSession" | "EndSession") => {
                client.call::<_, _, ()>("EndSessionResponse", &(true, ""))?;
            }
            Some("Stop") => {
                ENDING.store(true, Ordering::Release);
                native::request(bars::EXIT as i32);
                native::wake();
            }
            _ => {}
        }
    }
    Ok(())
}

/// Opens the sign-out question of the session manager.
pub fn sign_out() {
    std::thread::spawn(|| {
        let result = Connection::session()
            .and_then(|bus| Proxy::new(&bus, MANAGER, "/org/gnome/SessionManager", MANAGER))
            .and_then(|manager| manager.call::<_, _, ()>("Logout", &0_u32));
        if let Err(error) = result {
            crate::log(&format!("Signing out: {error}"));
        }
    });
}
