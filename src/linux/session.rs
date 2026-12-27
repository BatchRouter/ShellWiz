//! ShellWiz as the whole desktop, chosen on the login screen.
//!
//! With X11, the session manager starts the window manager and ShellWiz, keeps
//! both running and handles sign-out. With Wayland, our own window manager
//! does. See `packaging/linux`.
use crate::{
    app_theme, autostart, bars, input_settings, native,
    power_menu::Power,
    qt_theme, session_keys,
    window::Op,
    wm::{self, WindowManager, ours::messages::Ask},
};
use std::{
    collections::HashMap,
    os::unix::process::CommandExt,
    process::Command,
    sync::{
        Once,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use zbus::{
    blocking::{Connection, Proxy},
    zvariant::OwnedObjectPath,
};

const MANAGER: &str = "org.gnome.SessionManager";
const STARTUP_ID: &str = "DESKTOP_AUTOSTART_ID";
/// Our own window manager.
const WINDOWS: &str = "wiz-windows";

static OWN: AtomicBool = AtomicBool::new(false);
/// The person has turned on our own lock screen.
static OWN_LOCK: AtomicBool = AtomicBool::new(false);
static ENDING: AtomicBool = AtomicBool::new(false);

/// Turns this process into the session manager. Returns only when that fails.
pub fn sign_in(arguments: &[String]) -> Result<(), String> {
    if arguments.first().is_some_and(|first| first == "--wayland") {
        return sign_in_with_own_windows();
    }
    let mut manager = Command::new("cinnamon-session");
    manager.args(["--session", "shellwiz"]).args(arguments);
    dress(&mut manager);
    Err(format!("Starting cinnamon-session: {}", manager.exec()))
}

/// Puts other apps in our colors, unless the person chose theirs. Only the
/// environment of the session says so, so no file of theirs is changed.
fn dress(manager: &mut Command) {
    // Nobody should be kept from signing in by a color.
    if std::env::var_os(app_theme::VARIABLE).is_none() {
        match app_theme::save() {
            Ok(()) => drop(manager.env(app_theme::VARIABLE, app_theme::NAME)),
            Err(error) => crate::log(&format!("Theme for other apps: {error}")),
        }
    }
    match qt_theme::save(&app_theme::palette()) {
        Ok(folder) => drop(manager.envs(qt_theme::session_env(&folder, |name| {
            std::env::var_os(name)
        }))),
        Err(error) => crate::log(&format!("Colors for Qt apps: {error}")),
    }
}

/// Our own window manager is the display server too. It starts this program
/// again as the taskbar and ends when that ends.
fn sign_in_with_own_windows() -> Result<(), String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    // A copy that was not installed has both programs in one folder.
    let beside = program.with_file_name(WINDOWS);
    let windows = if beside.is_file() {
        beside
    } else {
        WINDOWS.into()
    };
    let mut manager = Command::new(windows);
    // Most settings of apps have their home there, on every system.
    if std::env::var_os("XDG_CURRENT_DESKTOP").is_none_or(|names| names.is_empty()) {
        manager.env("XDG_CURRENT_DESKTOP", "Wiz:GNOME");
    }
    if let Some(path) = crate::old_links::path(&program) {
        manager.env("PATH", path);
    }
    dress(&mut manager);
    manager.envs(crate::pointer::session_env());
    manager.args(["--after", SIGNED_OUT, "--"]);
    manager.arg(program).arg("--session");
    Err(format!("Starting the window manager: {}", manager.exec()))
}

/// Runs at the very end of a session with our own window manager.
pub const SIGNED_OUT: &str = "--signed-out";

pub fn signed_out() -> Result<(), String> {
    Connection::session()
        .and_then(|bus| withdraw_theme(&bus))
        .map_err(|error| format!("Theme for other apps: {error}"))
}

/// Turns this process into the window manager. Returns only when that fails.
pub fn manage_windows() -> Result<(), String> {
    let mut manager = Command::new("muffin");
    match app_theme::title_bars() {
        Ok(folder) => drop(manager.env("XDG_DATA_HOME", folder)),
        Err(error) => crate::log(&format!("Theme for title bars: {error}")),
    }
    Err(format!("Starting muffin: {}", manager.exec()))
}

/// The session manager shares its environment with services that can outlive
/// the session. Without this, they could open apps with the ShellWiz theme in
/// the next desktop.
fn withdraw_theme(bus: &Connection) -> zbus::Result<()> {
    let mut vars = Vec::new();
    if std::env::var(app_theme::VARIABLE).as_deref() == Ok(app_theme::NAME) {
        vars.push((app_theme::VARIABLE, None));
    }
    if let Some(folder) = qt_theme::own_folder() {
        vars.extend(qt_theme::to_withdraw(&folder, |name| {
            std::env::var_os(name)
        }));
    }
    if vars.is_empty() {
        return Ok(());
    }
    const BUS: &str = "org.freedesktop.DBus";
    const SYSTEMD: &str = "org.freedesktop.systemd1";
    let said: HashMap<&str, &str> = vars
        .iter()
        .map(|(name, value)| (*name, value.as_deref().unwrap_or_default()))
        .collect();
    Proxy::new(bus, BUS, "/org/freedesktop/DBus", BUS)?
        .call::<_, _, ()>("UpdateActivationEnvironment", &said)?;
    let gone: Vec<&str> = vars
        .iter()
        .filter(|(_, value)| value.is_none())
        .map(|(name, _)| *name)
        .collect();
    let back: Vec<String> = vars
        .iter()
        .filter_map(|(name, value)| Some(format!("{name}={}", value.as_ref()?)))
        .collect();
    Proxy::new(
        bus,
        SYSTEMD,
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
    )?
    .call("UnsetAndSetEnvironment", &(gone, back))
}

/// Marks this process as the taskbar of its own session.
pub fn join() {
    OWN.store(true, Ordering::Release);
}

/// Without ShellWiz there would be no taskbar at all, so leaving means
/// signing out.
pub fn own() -> bool {
    OWN.load(Ordering::Acquire)
}

/// Follows the choice of the person, in a session with our window manager.
pub fn use_own_lock(on: bool) {
    static TOLD: Once = Once::new();
    let mut news = OWN_LOCK.swap(on, Ordering::AcqRel) != on;
    TOLD.call_once(|| news = true);
    if news {
        share_idle();
    }
}

/// Tells our window manager when to turn the screen dark, and when to lock it.
pub fn share_idle() {
    let Some(ours) = wm::ours::get().filter(|_| own()) else {
        return;
    };
    std::thread::spawn(move || {
        let (dark, lock, sleep) = crate::pages::lock_screen::idle();
        let on = OWN_LOCK.load(Ordering::Acquire);
        let lock = lock.filter(|_| on);
        for ask in [Ask::Idle { dark, lock }, Ask::Locking { on, sleep }] {
            if let Err(error) = ours.ask(&ask) {
                crate::log(&error);
            }
        }
    });
}

/// The session manager asked every app to close.
pub fn ending() -> bool {
    ENDING.load(Ordering::Acquire)
}

/// Tells the session manager that apps can start now. Called after the first
/// frame, when tray icons have a place to go.
pub fn ready() {
    static READY: Once = Once::new();
    if !own() {
        return;
    }
    if wm::ours::get().is_some() {
        READY.call_once(|| {
            input_settings::follow();
            crate::snap::keep_rules(&crate::window_sets::saved().rules);
            session_keys::follow();
            // After a crash the apps of the sign-in are still there.
            if !crate::keeper::again() {
                autostart::run();
            }
        });
    } else {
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
                if let Err(error) = withdraw_theme(&bus) {
                    crate::log(&format!("Theme for other apps: {error}"));
                }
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

/// The session manager asks before it ends anything. In our own session, an
/// app with unsaved work asks, and the rest closes.
pub fn power(choice: Power) -> Result<(), String> {
    if let Some(ours) = wm::ours::get().filter(|_| own()) {
        match choice {
            Power::SignOut => return ours.ask(&Ask::SignOut),
            Power::Restart | Power::ShutDown => {
                close_all(ours)?;
                let (method, failed) = match choice {
                    Power::Restart => ("Reboot", "Couldn’t restart"),
                    _ => ("PowerOff", "Couldn’t shut down"),
                };
                return login(method).map_err(|error| format!("{failed}: {error}"));
            }
            Power::Lock | Power::Sleep => {}
        }
    }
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
        Power::Sleep => sleep(lock, suspend),
        Power::SignOut => (manage("Logout"), "Couldn’t sign out"),
        Power::Restart => (manage("Reboot"), "Couldn’t restart"),
        Power::ShutDown => (manage("Shutdown"), "Couldn’t shut down"),
    };
    result.map_err(|error| format!("{failed}: {error}"))
}

/// A computer that wakes up should ask for the password, so it stays awake when
/// the screen cannot be locked. The text says which step failed.
fn sleep(
    lock: impl FnOnce() -> zbus::Result<()>,
    suspend: impl FnOnce() -> zbus::Result<()>,
) -> (zbus::Result<()>, &'static str) {
    match lock() {
        Ok(()) => (suspend(), "Couldn’t go to sleep"),
        error => (
            error,
            "Couldn’t lock the screen, so the computer stays awake",
        ),
    }
}

/// Asks our own lock screen, or the one of the desktop, which D-Bus starts
/// when needed.
fn lock() -> zbus::Result<()> {
    if let Some(ours) = wm::ours::get().filter(|_| own()) {
        let locked = if OWN_LOCK.load(Ordering::Acquire) {
            ours.lock()
        } else {
            Err("Turn on the new lock screen in Settings first.".into())
        };
        return locked.map_err(zbus::Error::Failure);
    }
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

/// Asks every app to close and waits until they have. One that asks back stops
/// the whole thing, so no work is lost.
fn close_all(ours: &wm::ours::Ours) -> Result<(), String> {
    const PATIENCE: Duration = Duration::from_secs(20);
    for window in ours.windows() {
        ours.apply(Op::Close, window.id)?;
    }
    let start = Instant::now();
    while !ours.windows().is_empty() {
        if start.elapsed() > PATIENCE {
            let names: Vec<_> = ours
                .windows()
                .into_iter()
                .map(|window| window.title)
                .collect();
            return Err(format!("Still open: {}", names.join(", ")));
        }
        if !ours.wait(Duration::from_secs(1)) {
            break;
        }
    }
    Ok(())
}

fn suspend() -> zbus::Result<()> {
    login("Suspend")
}

/// Asks the part of the system that looks after the whole computer.
fn login(method: &str) -> zbus::Result<()> {
    const LOGIN: &str = "org.freedesktop.login1";
    let bus = Connection::system()?;
    // True lets the system ask for a password when its rules need one.
    Proxy::new(
        &bus,
        LOGIN,
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )?
    .call(method, &true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unlocked_computer_is_not_put_to_sleep() {
        let mut slept = false;
        let (result, _) = sleep(
            || Err(zbus::Error::Failure("no lock screen".into())),
            || {
                slept = true;
                Ok(())
            },
        );
        assert!(result.is_err() && !slept);
        assert!(sleep(|| Ok(()), || Ok(())).0.is_ok());
    }
}
