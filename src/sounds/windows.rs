//! The sounds of Windows. The registry names a file for each event.
use super::{Event, file_name, write};
use crate::registry;
use std::{io, path::PathBuf, ptr::null_mut};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};

/// The names of the system for the events that it has.
const NAMES: [(&str, Event); 13] = [
    ("Notification.Default", Event::Message),
    ("Notification.IM", Event::Message),
    ("Notification.Mail", Event::Message),
    ("Notification.Reminder", Event::Message),
    ("SystemNotification", Event::Message),
    ("SystemAsterisk", Event::Attention),
    (".Default", Event::Attention),
    ("SystemExclamation", Event::Warning),
    ("LowBatteryAlarm", Event::Warning),
    ("SystemHand", Event::Problem),
    ("CriticalBatteryAlarm", Event::Problem),
    ("DeviceConnect", Event::Connected),
    ("DeviceDisconnect", Event::Removed),
];
/// What the registry had before ours, in the settings folder.
const BEFORE: &str = "sounds-before.json";

fn key(name: &str) -> String {
    format!(r"AppEvents\Schemes\Apps\.Default\{name}\.Current")
}

fn settings() -> Result<PathBuf, String> {
    shellwiz::settings_dir().ok_or_else(|| "There is no settings folder.".into())
}

/// The folder with our sounds, which it makes first.
fn folder() -> Result<PathBuf, String> {
    let folder = settings()?.join("sounds");
    write(&folder).map_err(|error| format!("The sounds could not be saved: {error}"))?;
    Ok(folder)
}

pub fn chosen() -> Option<bool> {
    let ours = settings().ok()?.join("sounds").join(file_name(NAMES[0].1));
    let now = registry::read(&key(NAMES[0].0), "");
    Some(now.is_some_and(|now| now.eq_ignore_ascii_case(&ours.to_string_lossy())))
}

pub fn choose(on: bool) -> Result<(), String> {
    let before = settings()?.join(BEFORE);
    let now = chosen() == Some(true);
    if !on {
        return if now {
            registry::give_back(&before)
        } else {
            Ok(())
        };
    }
    let folder = folder()?;
    let keys = NAMES.map(|(name, _)| key(name));
    if !now {
        let values: Vec<_> = keys.iter().map(|key| (key.as_str(), "")).collect();
        registry::keep(&before, &values)?;
    }
    for (key, (_, event)) in keys.iter().zip(NAMES) {
        let file = folder.join(file_name(event));
        registry::write(key, "", Some(&file.to_string_lossy()))?;
    }
    Ok(())
}

pub fn listen(event: Event) -> Result<(), String> {
    let file = folder()?.join(file_name(event));
    let file: Vec<u16> = file.to_string_lossy().encode_utf16().chain([0]).collect();
    // SAFETY: the path ends with zero.
    let played = unsafe {
        PlaySoundW(
            file.as_ptr(),
            null_mut(),
            SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
        )
    };
    if played == 0 {
        let error = io::Error::last_os_error();
        return Err(format!("The sound could not be played: {error}"));
    }
    Ok(())
}
