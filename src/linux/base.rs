//! Linux basics shared by the desktop and its library code.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::path::PathBuf;

/// The X11 window ID, or 0 when the window lives on Wayland.
pub fn hwnd(frame: &impl HasWindowHandle) -> isize {
    match frame.window_handle().map(|handle| handle.as_raw()) {
        Ok(RawWindowHandle::Xlib(handle)) => handle.window as isize,
        Ok(RawWindowHandle::Xcb(handle)) => handle.window.get() as isize,
        _ => 0,
    }
}

/// Scaling comes from the display server.
pub fn init_dpi() {}

pub fn local_time() -> crate::LocalTime {
    let mut time: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        libc::localtime_r(&now, &mut time);
    }
    crate::LocalTime {
        year: time.tm_year + 1900,
        month: time.tm_mon as u16 + 1,
        day: time.tm_mday as u16,
        weekday: time.tm_wday as u16,
        hour: time.tm_hour as u16,
        minute: time.tm_min as u16,
        second: time.tm_sec as u16,
    }
}

/// `$XDG_CONFIG_HOME`, or `~/.config`. CoreWiz keeps its colors there too.
pub fn settings_base() -> Option<PathBuf> {
    absolute("XDG_CONFIG_HOME").or_else(|| absolute("HOME").map(|home| home.join(".config")))
}

/// An environment variable that holds an absolute path.
pub fn absolute(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}
