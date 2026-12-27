//! Our own sounds for what happens on the computer. The system keeps them, so
//! its own programs play them too, and the ones from before come back when
//! ours are no longer wanted.
mod make;
#[cfg_attr(target_os = "linux", path = "linux/sounds.rs")]
#[cfg_attr(windows, path = "sounds/windows.rs")]
#[cfg_attr(not(any(target_os = "linux", windows)), path = "sounds/none.rs")]
mod native;

#[cfg(target_os = "linux")]
pub use native::{end_trial, play, play_file};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Message,
    Warning,
    Problem,
    Attention,
    Connected,
    Removed,
    Volume,
    Done,
    Window,
    Hello,
    Goodbye,
    Alarm,
}

/// Each with its names in the standard for sound themes, which is what apps
/// ask for. The first one is the name of the file.
const EVENTS: [(Event, &[&str]); 12] = [
    (
        Event::Message,
        &[
            "message-new-instant",
            "message",
            "message-new-email",
            "dialog-information",
        ],
    ),
    (
        Event::Warning,
        &["dialog-warning", "battery-low", "battery-caution"],
    ),
    (Event::Problem, &["dialog-error", "suspend-error"]),
    (
        Event::Attention,
        &[
            "bell",
            "window-attention",
            "dialog-question",
            "window-question",
        ],
    ),
    (
        Event::Connected,
        &[
            "device-added",
            "power-plug",
            "network-connectivity-established",
        ],
    ),
    (
        Event::Removed,
        &[
            "device-removed",
            "power-unplug",
            "network-connectivity-lost",
        ],
    ),
    (Event::Volume, &["audio-volume-change"]),
    (Event::Done, &["complete", "trash-empty"]),
    (Event::Window, &["window-switch"]),
    (Event::Hello, &["service-login", "desktop-login"]),
    (Event::Goodbye, &["service-logout", "desktop-logout"]),
    (Event::Alarm, &["alarm-clock-elapsed"]),
];

fn names(event: Event) -> &'static [&'static str] {
    let mut all = EVENTS.iter();
    all.find(|(one, _)| *one == event)
        .map_or(&[], |(_, names)| names)
}

fn file_name(event: Event) -> String {
    format!("{}.wav", names(event).first().unwrap_or(&"bell"))
}

/// Whether ours are chosen. `None` where they cannot be.
pub fn chosen() -> Option<bool> {
    native::chosen()
}

pub fn choose(on: bool) -> Result<(), String> {
    native::choose(on)
}

/// Lets the person hear one, also before ours are chosen.
pub fn listen(event: Event) -> Result<(), String> {
    native::listen(event)
}

/// Writes the sound files that are missing.
fn write(folder: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for (event, _) in EVENTS {
        let path = folder.join(file_name(event));
        if !path.is_file() {
            crate::looks::save(&path, &make::wav(event))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_event_has_names_of_its_own() {
        let all: Vec<_> = EVENTS.iter().flat_map(|(_, names)| *names).collect();
        let once: std::collections::HashSet<_> = all.iter().collect();
        assert_eq!(once.len(), all.len());
        for (event, _) in EVENTS {
            assert!(!names(event).is_empty(), "{event:?}");
        }
    }
}
