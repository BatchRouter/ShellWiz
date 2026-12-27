//! Whether an app covers the whole screen right now.
use crate::wm::{ours, x11};
use x11rb::protocol::xproto::ConnectionExt as _;

/// Asks the display server, so never call this while drawing.
pub fn filled() -> bool {
    if let Some(ours) = ours::get() {
        let desk = ours.desk();
        let mut windows = desk.windows.iter();
        return windows.any(|window| window.fullscreen && Some(window.id) == desk.active);
    }
    let Some(server) = x11::server() else {
        return false;
    };
    let active = server.active();
    if active == 0 || server.pid(active) == std::process::id() {
        return false;
    }
    let Some(full) = server
        .connection
        .intern_atom(false, b"_NET_WM_STATE_FULLSCREEN")
        .ok()
        .and_then(|cookie| cookie.reply().ok())
    else {
        return false;
    };
    server
        .numbers(active as u32, server.atoms._NET_WM_STATE, 32)
        .contains(&full.atom)
}
