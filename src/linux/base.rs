//! Linux basics shared by the desktop and its library code.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    fs::File,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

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

/// Local time as seconds since 1970. `None` when the clock skips this time.
pub fn seconds(time: crate::LocalTime) -> Option<i64> {
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    parts.tm_year = time.year - 1900;
    parts.tm_mon = i32::from(time.month) - 1;
    parts.tm_mday = i32::from(time.day);
    parts.tm_hour = i32::from(time.hour);
    parts.tm_min = i32::from(time.minute);
    parts.tm_sec = i32::from(time.second);
    parts.tm_isdst = -1;
    let seconds = unsafe { libc::mktime(&mut parts) };
    (seconds != -1).then_some(seconds)
}

/// The C library reads the time zone once, so a new one needs this.
pub fn reload_time_zone() {
    unsafe extern "C" {
        fn tzset();
    }
    unsafe { tzset() }
}

/// Names the folder that a trial keeps everything in, so that nothing of it is
/// left. Set for the desktop that is tried out and for its own windows.
pub const TRIAL: &str = "SHELLWIZ_TRIAL";

pub fn trial() -> Option<PathBuf> {
    absolute(TRIAL)
}

/// `$XDG_CONFIG_HOME`, or `~/.config`. CoreWiz keeps its colors there too.
pub fn settings_base() -> Option<PathBuf> {
    absolute("XDG_CONFIG_HOME").or_else(|| absolute("HOME").map(|home| home.join(".config")))
}

/// The log stays in the person's own state folder, not in the shared /tmp.
pub fn log_folder() -> Option<PathBuf> {
    if let Some(trial) = trial() {
        return Some(trial.join("log"));
    }
    let state = absolute("XDG_STATE_HOME")
        .or_else(|| absolute("HOME").map(|home| home.join(".local/state")))?;
    Some(state.join("ShellWiz"))
}

pub fn log_file() -> Option<File> {
    open_log(&log_folder()?).ok()
}

/// Only the person can read it, because it can contain names of files.
fn open_log(folder: &Path) -> std::io::Result<File> {
    std::fs::create_dir_all(folder)?;
    // Nothing empties this folder, so a long log is put aside.
    crate::keep_log_short(&folder.join("ShellWiz.log"));
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .open(folder.join("ShellWiz.log"))?;
    file.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    Ok(file)
}

/// An environment variable that holds an absolute path.
pub fn absolute(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// The person's full name, or their account name when they have not given one.
pub fn person() -> String {
    // SAFETY: getpwuid returns a record that stays valid until the next call,
    // and the texts are copied out of it at once.
    let account = unsafe {
        let record = libc::getpwuid(libc::getuid());
        if record.is_null() {
            return String::new();
        }
        let text = |start: *const libc::c_char| {
            if start.is_null() {
                String::new()
            } else {
                std::ffi::CStr::from_ptr(start)
                    .to_string_lossy()
                    .into_owned()
            }
        };
        (text((*record).pw_gecos), text((*record).pw_name))
    };
    full_name(&account.0).unwrap_or(&account.1).to_owned()
}

/// The first field of the account's description. The others are for an office
/// address and phone numbers.
fn full_name(description: &str) -> Option<&str> {
    let name = description.split(',').next()?.trim();
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn only_the_person_can_read_the_log() {
        let folder = std::env::temp_dir().join(format!("shellwiz-log-{}", std::process::id()));
        let path = folder.join("ShellWiz.log");
        let mode = || path.metadata().unwrap().permissions().mode() & 0o777;
        writeln!(open_log(&folder).unwrap(), "one").unwrap();
        assert_eq!(mode(), 0o600);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        writeln!(open_log(&folder).unwrap(), "two").unwrap();
        assert_eq!(mode(), 0o600);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "one\ntwo\n");
        let long = crate::MAX_LOG + 1;
        open_log(&folder).unwrap().set_len(long).unwrap();
        assert_eq!(open_log(&folder).unwrap().metadata().unwrap().len(), 0);
        let old = folder.join("ShellWiz.old.log");
        assert_eq!(old.metadata().unwrap().len(), long);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn the_full_name_is_the_first_field() {
        assert_eq!(full_name("Example Person,,,"), Some("Example Person"));
        assert_eq!(full_name("Example"), Some("Example"));
        assert_eq!(full_name(",,,"), None);
        assert_eq!(full_name(""), None);
    }
}
