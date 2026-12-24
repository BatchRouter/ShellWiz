//! ShellWiz as the whole desktop, chosen on the login screen.
//!
//! The session manager starts the window manager and ShellWiz, keeps both
//! running and handles sign-out. See `packaging/linux`.
use crate::{bars, native, power_menu::Power};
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
        if let Err(error) = power(Power::SignOut) {
            crate::log(&error);
        }
    });
}

/// The session manager asks before it ends anything.
pub fn power(choice: Power) -> Result<(), String> {
    let manage = |method: &str| {
        let bus = Connection::session()?;
        let manager = Proxy::new(&bus, MANAGER, "/org/gnome/SessionManager", MANAGER)?;
        match choice {
            Power::SignOut => manager.call(method, &0_u32),
            _ => manager.call(method, &()),
        }
    };
    let (result, failed): (zbus::Result<()>, _) = match choice {
        Power::Lock => (lock(), "Couldn’t lock the screen"),
        Power::Sleep => {
            // A computer that wakes up should ask for the password.
            if let Err(error) = lock() {
                crate::log(&format!("Locking before sleep: {error}"));
            }
            (suspend(), "Couldn’t go to sleep")
        }
        Power::SignOut => (manage("Logout"), "Couldn’t sign out"),
        Power::Restart => (manage("Reboot"), "Couldn’t restart"),
        Power::ShutDown => (manage("Shutdown"), "Couldn’t shut down"),
    };
    result.map_err(|error| format!("{failed}: {error}"))
}

/// Asks the desktop's own lock screen, which D-Bus starts when needed.
fn lock() -> zbus::Result<()> {
    let bus = Connection::session()?;
    let call = |name: &'static str, path: &'static str| Proxy::new(&bus, name, path, name);
    call("org.cinnamon.ScreenSaver", "/org/cinnamon/ScreenSaver")?
        .call("Lock", &"")
        .or_else(|_| call("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver")?.call("Lock", &()))
        .or_else(|_| {
            call(
                "org.freedesktop.ScreenSaver",
                "/org/freedesktop/ScreenSaver",
            )?
            .call("Lock", &())
        })
}

fn suspend() -> zbus::Result<()> {
    const LOGIN: &str = "org.freedesktop.login1";
    let bus = Connection::system()?;
    // True lets the system ask for a password when its rules need one.
    Proxy::new(
        &bus,
        LOGIN,
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )?
    .call("Suspend", &true)
}
