//! The desktop's own choice about animations.
use super::super::control;
use crate::wm::{ours::Ask, x11};
use eframe::egui::Rect;
use std::sync::{
    Mutex, Once, OnceLock,
    atomic::{AtomicBool, Ordering},
};
use x11rb::{
    connection::Connection,
    protocol::{
        shape::{self, ConnectionExt as _},
        xproto::{ClipOrdering, ConnectionExt, Rectangle},
    },
};

static ALLOWED: AtomicBool = AtomicBool::new(true);
const KEY: &str = "enable-animations";

pub fn allowed() -> bool {
    static WATCH: Once = Once::new();
    WATCH.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("animations".into())
            .spawn(watch);
    });
    ALLOWED.load(Ordering::Relaxed)
}

/// Reads the setting and then waits for changes, so nothing has to ask again
/// and again.
fn watch() {
    let Some(schema) = [
        "org.cinnamon.desktop.interface",
        "org.gnome.desktop.interface",
    ]
    .into_iter()
    .find(|schema| {
        schema.contains("cinnamon") == (control::desktop() == control::Desktop::Cinnamon)
            && control::has_key(schema, KEY)
    }) else {
        return;
    };
    control::watch(schema, Some(KEY), |line| {
        if line.is_empty() {
            if let Ok(value) = control::get(schema, KEY) {
                note(&value);
            }
        } else {
            note(line);
        }
    });
}

/// Takes `true`, or `enable-animations: true` from the monitor.
fn note(line: &str) {
    match line.rsplit(' ').next() {
        Some("true") => ALLOWED.store(true, Ordering::Relaxed),
        Some("false") => ALLOWED.store(false, Ordering::Relaxed),
        _ => {}
    }
}

/// Windows of our own window manager move only when everything else does.
pub fn tell(on: bool) {
    static TOLD: Mutex<Option<bool>> = Mutex::new(None);
    let Some(ours) = crate::wm::ours::get().filter(|_| crate::session::own()) else {
        return;
    };
    let mut told = TOLD.lock().unwrap();
    if *told != Some(on) && ours.ask(&Ask::Animate { on }).is_ok() {
        *told = Some(on);
    }
}

/// Whether the window manager blends windows with what is behind them.
pub fn blends() -> bool {
    static BLENDS: OnceLock<bool> = OnceLock::new();
    *BLENDS.get_or_init(|| {
        let Some(server) = x11::server() else {
            // Wayland always does.
            return true;
        };
        let connection = &server.connection;
        let name = b"_NET_WM_CM_S0";
        let owner = || {
            let atom = connection.intern_atom(false, name).ok()?.reply().ok()?.atom;
            Some(
                connection
                    .get_selection_owner(atom)
                    .ok()?
                    .reply()
                    .ok()?
                    .owner,
            )
        };
        owner().is_some_and(|owner| owner != 0)
    })
}

/// Shows `area`, in pixels of the window, without letting it take clicks.
/// `None` shows only what takes clicks again.
pub fn also_show(window: isize, area: Option<Rect>) {
    // Our own window manager shows the whole window and only asks where it takes clicks.
    if crate::wm::ours::get().is_some() {
        return;
    }
    let Some(server) = x11::server() else { return };
    let (connection, window) = (&server.connection, window as u32);
    let _ = match area {
        Some(area) => {
            let (left, top) = (area.left().floor(), area.top().floor());
            let visible = Rectangle {
                x: left as i16,
                y: top as i16,
                width: (area.right().ceil() - left).max(0.) as u16,
                height: (area.bottom().ceil() - top).max(0.) as u16,
            };
            connection.shape_rectangles(
                shape::SO::UNION,
                shape::SK::BOUNDING,
                ClipOrdering::UNSORTED,
                window,
                0,
                0,
                &[visible],
            )
        }
        None => connection.shape_combine(
            shape::SO::SET,
            shape::SK::BOUNDING,
            shape::SK::INPUT,
            window,
            0,
            0,
            window,
        ),
    };
    let _ = connection.flush();
}
