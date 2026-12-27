//! What apps may do, and how the two places that decide it are read.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Camera,
    Microphone,
    /// Only in the list of what is in use.
    Screen,
    Location,
    Notifications,
    Background,
    Screenshot,
    /// Of an app in a box, from here on.
    Devices,
    Sound,
    Files,
}

/// Kept in the permission store, each in a table of its own.
pub const STORED: [Kind; 6] = [
    Kind::Camera,
    Kind::Microphone,
    Kind::Location,
    Kind::Notifications,
    Kind::Background,
    Kind::Screenshot,
];

impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Self::Camera => "Camera",
            Self::Microphone => "Microphone",
            Self::Screen => "Screen",
            Self::Location => "Location",
            Self::Notifications => "Notifications",
            Self::Background => "Run in the background",
            Self::Screenshot => "Take pictures of the screen",
            Self::Devices => "All devices, also the camera",
            Self::Sound => "Sound and microphone",
            Self::Files => "Your files",
        }
    }

    /// The table and the name in it.
    pub fn table(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Camera => Some(("devices", "camera")),
            Self::Microphone => Some(("devices", "microphone")),
            Self::Location => Some(("location", "location")),
            Self::Notifications => Some(("notifications", "notification")),
            Self::Background => Some(("background", "background")),
            Self::Screenshot => Some(("screenshot", "screenshot")),
            Self::Screen | Self::Devices | Self::Sound | Self::Files => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permission {
    pub kind: Kind,
    pub on: bool,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub permissions: Vec<Permission>,
    /// It can start programs outside its box.
    pub escapes: bool,
}

/// A program that records right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    /// `Camera` or `Microphone`.
    pub kind: Kind,
    pub app: String,
    pub name: String,
}

/// Whether a stored answer allows it, and what to say about it.
pub fn stored(kind: Kind, values: &[String]) -> (bool, String) {
    let first = values.first().map_or("", String::as_str);
    if kind == Kind::Location {
        let used = values
            .get(1)
            .and_then(|seconds| seconds.parse::<u64>().ok());
        let detail = used
            .filter(|seconds| *seconds > 0)
            .map(|seconds| format!("Last used {}", day(seconds)))
            .unwrap_or_default();
        return (!matches!(first, "" | "NONE"), detail);
    }
    let detail = if first == "ask" {
        "Asks each time".to_owned()
    } else {
        String::new()
    };
    (first == "yes", detail)
}

/// What to store for a switch that was turned.
pub fn store_values(kind: Kind, on: bool, old: &[String]) -> Vec<String> {
    let word = |word: &str| word.to_owned();
    if kind == Kind::Location {
        // The second value is when it was last used, which stays.
        let used = old.get(1).cloned().unwrap_or_else(|| word("0"));
        return vec![word(if on { "EXACT" } else { "NONE" }), used];
    }
    vec![word(if on { "yes" } else { "no" })]
}

/// The date of a time in seconds, by the calendar of the world's zero meridian.
fn day(seconds: u64) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let days = (seconds / 86_400).min(3_000_000) + 719_468;
    let era = days / 146_097;
    let of_era = days - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let number = of_year - (153 * shifted + 2) / 5 + 1;
    let month = (shifted + 2) % 12;
    let year = year_of_era + era * 400 + u64::from(month < 2);
    format!("{number} {} {year}", MONTHS[month as usize])
}

type Name = (&'static str, String);

/// What the box of one app lets through, after all layers on top of each other.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Context {
    granted: BTreeSet<Name>,
    /// Everything that any layer ever granted, with how.
    asked: BTreeMap<Name, String>,
    host: bool,
    bus: bool,
}

const GROUPS: [&str; 3] = ["devices", "sockets", "filesystems"];

impl Context {
    /// Takes in what the app ships with, or one file that changes it.
    pub fn apply(&mut self, text: &str) {
        let mut section = "";
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                section = line;
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if section == "[Session Bus Policy]" && key == "org.freedesktop.Flatpak" {
                self.host = value == "talk" || value == "own";
            }
            let Some(group) = GROUPS.into_iter().find(|group| *group == key) else {
                continue;
            };
            if section != "[Context]" {
                continue;
            }
            for item in value.split(';').filter(|item| !item.is_empty()) {
                let (item, on) = match item.strip_prefix('!') {
                    Some(item) => (item, false),
                    None => (item, true),
                };
                let (name, mode) = match item.rsplit_once(':') {
                    Some((name, mode @ ("ro" | "rw" | "create"))) => (name, mode),
                    _ => (item, ""),
                };
                if group == "sockets" && name == "session-bus" {
                    self.bus = on;
                }
                let name = (group, name.to_owned());
                if on {
                    self.granted.insert(name.clone());
                    self.asked.insert(name, mode.to_owned());
                } else {
                    self.granted.remove(&name);
                }
            }
        }
    }

    pub fn escapes(&self) -> bool {
        self.host || self.bus
    }

    /// The things behind one switch.
    fn names(&self, kind: Kind) -> Vec<(&Name, &String)> {
        let wanted = |(group, name): &Name| match kind {
            Kind::Devices => *group == "devices" && name == "all",
            Kind::Sound => {
                (*group == "sockets" && name == "pulseaudio")
                    || (*group == "filesystems" && name == "xdg-run/pipewire-0")
            }
            Kind::Files => *group == "filesystems" && folder(name).is_some(),
            _ => false,
        };
        self.asked.iter().filter(|(name, _)| wanted(name)).collect()
    }

    /// The switches of this app. Only for what it has asked for.
    pub fn permissions(&self) -> Vec<Permission> {
        [Kind::Devices, Kind::Sound, Kind::Files]
            .into_iter()
            .filter_map(|kind| {
                let names = self.names(kind);
                if names.is_empty() {
                    return None;
                }
                let on = names.iter().any(|(name, _)| self.granted.contains(*name));
                let detail = if kind == Kind::Files {
                    let shown = names
                        .iter()
                        .filter(|(name, _)| !on || self.granted.contains(*name));
                    let shown: Vec<_> = shown
                        .filter_map(|((_, name), mode)| {
                            let folder = folder(name)?;
                            Some(if mode.as_str() == "ro" {
                                format!("{folder} (read only)")
                            } else {
                                folder
                            })
                        })
                        .collect();
                    shown.join(", ")
                } else {
                    String::new()
                };
                Some(Permission { kind, on, detail })
            })
            .collect()
    }

    pub fn on(&self, kind: Kind) -> bool {
        let names = self.names(kind);
        names.iter().any(|(name, _)| self.granted.contains(*name))
    }

    /// The arguments for the tool that changes one switch, for one person only.
    pub fn change(&self, app: &str, kind: Kind, on: bool) -> Vec<String> {
        let mut arguments = vec!["override".to_owned(), "--user".to_owned()];
        for ((group, name), mode) in self.names(kind) {
            let option = match (*group, on) {
                ("devices", true) => "--device",
                ("devices", false) => "--nodevice",
                ("sockets", true) => "--socket",
                ("sockets", false) => "--nosocket",
                (_, true) => "--filesystem",
                (_, false) => "--nofilesystem",
            };
            if on && !mode.is_empty() {
                arguments.push(format!("{option}={name}:{mode}"));
            } else {
                arguments.push(format!("{option}={name}"));
            }
        }
        arguments.push(app.to_owned());
        arguments
    }
}

/// The name of a folder with a person's own files. `None` for all others.
fn folder(name: &str) -> Option<String> {
    let known = match name {
        "host" => "All files",
        "home" | "~" => "Home folder",
        "xdg-desktop" => "Desktop",
        "xdg-documents" => "Documents",
        "xdg-download" => "Downloads",
        "xdg-music" => "Music",
        "xdg-pictures" => "Pictures",
        "xdg-videos" => "Videos",
        "xdg-public-share" => "Public",
        "xdg-templates" => "Templates",
        _ => "",
    };
    if !known.is_empty() {
        return Some(known.to_owned());
    }
    let own = ["~/", "/home", "/media", "/run/media", "/mnt", "xdg-"];
    let start = own.into_iter().find(|start| name.starts_with(start))?;
    // Settings and working files of programs are not the person's files.
    let inside = ["xdg-run", "xdg-config", "xdg-cache", "xdg-data"];
    if start == "xdg-" && inside.iter().any(|other| name.starts_with(other)) {
        return None;
    }
    Some(match name.strip_prefix("xdg-") {
        Some(rest) => rest.to_owned(),
        None => name.to_owned(),
    })
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
