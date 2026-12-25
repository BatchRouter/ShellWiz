//! Watches the other windows while the bar can hide: whether one is in its
//! place, and whether an app asks for attention.
use crate::{
    bar_hide::{self, Other},
    wm::{self, ours, x11},
};
use std::{
    sync::{Mutex, PoisonError},
    time::Duration,
};
use x11rb::{
    properties::WmHints,
    protocol::xproto::{ConnectionExt as _, Window as XWindow},
};

/// Soon enough to feel at once, and rare enough to cost nothing.
const LOOK: Duration = Duration::from_millis(250);

/// The bar's display and its place there, while there is something to watch.
type Place = Option<([i32; 4], [i32; 4])>;
static PLACE: Mutex<Place> = Mutex::new(None);

pub fn watch(place: Place) {
    static STARTED: std::sync::Once = std::sync::Once::new();
    *PLACE.lock().unwrap_or_else(PoisonError::into_inner) = place;
    if let Some(ours) = ours::get() {
        // Our own window manager says it whenever something changes.
        heard(&ours.desk());
    } else if place.is_some() {
        STARTED.call_once(|| {
            std::thread::spawn(look);
        });
    }
}

/// The windows as our own window manager tells them.
pub fn heard(desk: &ours::Desk) {
    let place = *PLACE.lock().unwrap_or_else(PoisonError::into_inner);
    let others: Vec<_> = desk
        .windows
        .iter()
        .map(|window| other(window, desk.workspace))
        .collect();
    let covered = place.is_some_and(|(screen, bar)| bar_hide::covers(screen, bar, &others));
    if bar_hide::heard(covered, false) {
        super::wake();
    }
}

fn other(window: &ours::messages::Window, workspace: usize) -> Other {
    let here = window.workspace.is_none_or(|own| own == workspace);
    Other {
        bounds: window.area,
        maximized: window.maximized || window.fullscreen,
        shown: here && !window.minimized,
    }
}

fn look() {
    // Its own connection, so that drawing never waits for these questions.
    let Ok(server) = x11::Server::connect() else {
        crate::log("The taskbar cannot see the other windows.");
        return;
    };
    let atom = |name: &str| {
        let asked = server.connection.intern_atom(false, name.as_bytes()).ok()?;
        Some(asked.reply().ok()?.atom)
    };
    let (Some(attention), Some(desktop), Some(current)) = (
        atom("_NET_WM_STATE_DEMANDS_ATTENTION"),
        atom("_NET_WM_DESKTOP"),
        atom("_NET_CURRENT_DESKTOP"),
    ) else {
        return;
    };
    loop {
        std::thread::sleep(LOOK);
        let place = *PLACE.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((screen, bar)) = place else {
            if bar_hide::heard(false, false) {
                super::wake();
            }
            continue;
        };
        let first = |window: XWindow, name| server.numbers(window, name, 1).first().copied();
        let workspace = first(server.root, current);
        let mut asks = false;
        let mut others = Vec::new();
        for window in wm::WindowManager::windows(&server) {
            let id = window.id as XWindow;
            let states = server.numbers(id, server.atoms._NET_WM_STATE, 32);
            asks |= states.contains(&attention)
                || WmHints::get(&server.connection, id)
                    .ok()
                    .and_then(|cookie| cookie.reply().ok())
                    .flatten()
                    .is_some_and(|hints| hints.urgent);
            // The taskbar's own settings count, the bar itself does not.
            let here =
                first(id, desktop).is_none_or(|own| own == u32::MAX || Some(own) == workspace);
            let Some([left, top, right, bottom]) = server.geometry(window.id) else {
                continue;
            };
            // GTK apps draw their shadow inside their own window.
            let shadow = server.numbers(id, server.atoms._GTK_FRAME_EXTENTS, 4);
            let shadow = <[u32; 4]>::try_from(shadow).unwrap_or_default();
            let [s_left, s_right, s_top, s_bottom] = shadow.map(|side| side.min(1000) as i32);
            others.push(Other {
                bounds: [
                    left + s_left,
                    top + s_top,
                    right - s_right,
                    bottom - s_bottom,
                ],
                maximized: window.maximized,
                shown: here && !window.minimized,
            });
        }
        if bar_hide::heard(bar_hide::covers(screen, bar, &others), asks) {
            super::wake();
        }
    }
}
