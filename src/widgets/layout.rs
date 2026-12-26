//! Which widgets each display has and where they are, in `widgets.json`.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Clock,
    Storage,
    Load,
    Calendar,
    Notes,
    World,
    Network,
    Player,
    Tasks,
    Photos,
    Weather,
}

impl Kind {
    pub const ALL: [Self; 11] = [
        Self::Clock,
        Self::Storage,
        Self::Load,
        Self::Calendar,
        Self::Notes,
        Self::World,
        Self::Network,
        Self::Player,
        Self::Tasks,
        Self::Photos,
        Self::Weather,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Clock => "Clock",
            Self::Storage => "Storage space",
            Self::Load => "System load",
            Self::Calendar => "Calendar",
            Self::Notes => "Notes",
            Self::World => "World clock",
            Self::Network => "Network",
            Self::Player => "Player",
            Self::Tasks => "Tasks",
            Self::Photos => "Photos",
            Self::Weather => "Weather",
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

/// How far a widget is from the two edges that are closest to it, so that it
/// stays with them when the display changes its size.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Place {
    pub right: bool,
    pub bottom: bool,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, PartialEq, Debug, Serialize)]
pub struct Entry {
    pub kind: Kind,
    /// Removed widgets stay, so that they do not come back by themselves.
    pub on: bool,
    /// The switch in Settings as it was when this was written. Flipping the
    /// switch wins over what was done on the desktop before.
    pub switch: Option<bool>,
    pub size: Size,
    pub place: Option<Place>,
}

impl Entry {
    fn read(value: &Value) -> Option<Self> {
        let part = |name: &str| value.get(name).cloned().unwrap_or_default();
        Some(Self {
            kind: serde_json::from_value(part("kind")).ok()?,
            on: part("on").as_bool().unwrap_or(true),
            switch: part("switch").as_bool(),
            size: serde_json::from_value(part("size")).unwrap_or_default(),
            place: serde_json::from_value(part("place")).ok(),
        })
    }
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Display {
    pub entries: Vec<Entry>,
    /// Entries of a newer version, which are written back as they were.
    unknown: Vec<Value>,
}

impl Display {
    pub fn entry(&mut self, kind: Kind) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|entry| entry.kind == kind)
    }
}

/// The widgets of one display, each with the display it is saved for. The main
/// one also shows what belongs to displays that are not there now, one of each
/// kind, unless it has that kind itself.
pub fn shown<'a>(
    displays: &'a BTreeMap<String, Display>,
    name: &'a str,
    main: bool,
    there: &[&str],
    switches: Switches,
) -> (Vec<&'a Entry>, Vec<(&'a str, &'a Entry)>) {
    let on = |display: &'a Display| display.entries.iter().filter(|entry| entry.on);
    let own: Vec<_> = displays.get(name).into_iter().flat_map(on).collect();
    let mut visiting: Vec<(&str, &Entry)> = Vec::new();
    let away = displays
        .iter()
        .filter(|(home, _)| main && !there.contains(&home.as_str()));
    for (home, display) in away {
        for entry in on(display) {
            let kind = entry.kind;
            // A switch that was turned off counts wherever the widget was.
            let off = entry.switch.is_some() && switches.of(kind) == Some(false);
            let here = own.iter().any(|own| own.kind == kind)
                || visiting.iter().any(|(_, other)| other.kind == kind);
            if !off && !here {
                visiting.push((home, entry));
            }
        }
    }
    (own, visiting)
}

/// The switches in Settings for the widgets that have one.
#[derive(Clone, Copy, Default)]
pub struct Switches {
    pub clock: bool,
    pub storage: bool,
    pub load: bool,
    pub calendar: bool,
}

impl Switches {
    pub fn of(self, kind: Kind) -> Option<bool> {
        match kind {
            Kind::Clock => Some(self.clock),
            Kind::Storage => Some(self.storage),
            Kind::Load => Some(self.load),
            Kind::Calendar => Some(self.calendar),
            Kind::Notes | Kind::World | Kind::Network => None,
            Kind::Player | Kind::Tasks | Kind::Photos | Kind::Weather => None,
        }
    }
}

/// Makes a changed switch count. The switches are about the main display.
/// True when something has to be saved.
pub fn follow_switches(display: &mut Display, switches: Switches) -> bool {
    let mut changed = false;
    for kind in Kind::ALL {
        let Some(now) = switches.of(kind) else {
            continue;
        };
        match display.entry(kind) {
            Some(entry) if entry.switch != Some(now) => {
                if entry.switch.is_some() {
                    entry.on = now;
                }
                entry.switch = Some(now);
                changed = true;
            }
            Some(_) => {}
            None if now => {
                display.entries.push(Entry {
                    kind,
                    on: true,
                    switch: Some(true),
                    size: Size::Medium,
                    place: None,
                });
                changed = true;
            }
            None => {}
        }
    }
    changed
}

pub const CITIES: [&str; 3] = ["London", "New York", "Tokyo"];
const MOST_CITIES: usize = 12;

/// How long one picture of the photo widget stays.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Turn {
    Minutes,
    #[default]
    HalfHour,
    Day,
}

#[derive(Clone, Default, PartialEq, Eq, Debug, Serialize)]
pub struct Album {
    pub folder: Option<PathBuf>,
    pub turn: Turn,
}

impl Album {
    fn read(value: &Value) -> Self {
        let folder = value.get("folder").and_then(Value::as_str);
        let turn = value.get("turn").cloned().unwrap_or_default();
        Self {
            folder: folder.map(PathBuf::from),
            turn: serde_json::from_value(turn).unwrap_or_default(),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Stored {
    /// By the name of the connector. A display without an entry has what it
    /// always had.
    pub displays: BTreeMap<String, Display>,
    pub cities: Vec<String>,
    pub photos: Album,
}

impl Default for Stored {
    fn default() -> Self {
        Self {
            displays: BTreeMap::new(),
            cities: CITIES.map(str::to_owned).to_vec(),
            photos: Album::default(),
        }
    }
}

impl Stored {
    /// Every part is read on its own, so one broken part costs only itself.
    pub fn read(value: &Value) -> Self {
        let mut stored = Self::default();
        if let Some(cities) = value.get("cities").and_then(Value::as_array) {
            stored.cities = cities
                .iter()
                .filter_map(|city| city.as_str().map(str::to_owned))
                .take(MOST_CITIES)
                .collect();
        }
        if let Some(photos) = value.get("photos") {
            stored.photos = Album::read(photos);
        }
        let displays = value.get("displays").and_then(Value::as_object);
        for (name, entries) in displays.into_iter().flatten() {
            let Some(entries) = entries.as_array() else {
                continue;
            };
            let mut display = Display::default();
            for value in entries {
                match Entry::read(value) {
                    Some(entry) if display.entry(entry.kind).is_none() => {
                        display.entries.push(entry);
                    }
                    Some(_) => {}
                    None => display.unknown.push(value.clone()),
                }
            }
            stored.displays.insert(name.clone(), display);
        }
        stored
    }

    pub fn write(&self) -> Vec<u8> {
        let displays: serde_json::Map<_, _> = self
            .displays
            .iter()
            .map(|(name, display)| {
                let known = display.entries.iter().map(|entry| json!(entry));
                let all: Vec<Value> = known.chain(display.unknown.iter().cloned()).collect();
                (name.clone(), Value::Array(all))
            })
            .collect();
        let value = json!({
            "displays": displays,
            "cities": self.cities,
            "photos": self.photos,
        });
        format!("{value:#}").into_bytes()
    }

    /// A file that cannot be read is kept aside.
    pub fn load(path: &Path) -> Self {
        let Ok(bytes) = fs::read(path) else {
            return Self::default();
        };
        match serde_json::from_slice(&bytes) {
            Ok(value) => Self::read(&value),
            Err(_) => {
                let _ = fs::write(path.with_extension("unreadable.json"), bytes);
                Self::default()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_broken_entry_does_not_cost_the_others() {
        let found = Stored::read(&json!({
            "cities": ["Paris", 4],
            "displays": {
                "eDP-1": [
                    {"kind": "notes", "size": "huge", "place": "nowhere"},
                    {"kind": "moon", "on": true},
                    7,
                    {"kind": "clock", "on": false},
                ],
                "HDMI-1": 3,
            },
        }));
        assert_eq!(found.cities, ["Paris"]);
        let display = &found.displays["eDP-1"];
        let kinds: Vec<_> = display.entries.iter().map(|entry| entry.kind).collect();
        assert_eq!(kinds, [Kind::Notes, Kind::Clock]);
        assert_eq!(display.entries[0].size, Size::Medium);
        assert_eq!(display.entries[0].place, None);
        assert!(!display.entries[1].on);
        // What is not known is still there after saving.
        let again = Stored::read(&serde_json::from_slice(&found.write()).unwrap());
        assert_eq!(again, found);
        assert_eq!(again.displays["eDP-1"].unknown.len(), 2);
        assert_eq!(Stored::read(&json!(null)), Stored::default());
    }

    #[test]
    fn a_layout_from_before_still_loads() {
        let found = Stored::read(&json!({
            "cities": ["Paris"],
            "displays": {"eDP-1": [{"kind": "notes", "on": true, "size": "large",
                "place": {"right": true, "bottom": false, "x": 10.0, "y": 20.0}}]},
        }));
        assert_eq!(found.photos, Album::default());
        assert_eq!(found.displays["eDP-1"].entries[0].size, Size::Large);
        let mut new = found.clone();
        new.photos = Album {
            folder: Some("/pictures".into()),
            turn: Turn::Day,
        };
        let read =
            |stored: &Stored| Stored::read(&serde_json::from_slice(&stored.write()).unwrap());
        assert_eq!(read(&found), found);
        assert_eq!(read(&new), new);
    }

    #[test]
    fn a_flipped_switch_wins_over_the_desktop() {
        let mut switches = Switches {
            clock: true,
            ..Switches::default()
        };
        let mut display = Display::default();
        assert!(follow_switches(&mut display, switches));
        display.entry(Kind::Clock).unwrap().on = false;
        // Removed on the desktop, and it stays removed.
        assert!(!follow_switches(&mut display, switches));
        assert!(!display.entry(Kind::Clock).unwrap().on);
        switches.clock = false;
        assert!(follow_switches(&mut display, switches));
        switches.clock = true;
        assert!(follow_switches(&mut display, switches));
        assert!(display.entry(Kind::Clock).unwrap().on);
    }

    #[test]
    fn widgets_of_a_display_that_is_gone_visit_the_main_one() {
        let stored = Stored::read(&json!({"displays": {
            "eDP-1": [{"kind": "clock"}],
            "HDMI-1": [{"kind": "clock"}, {"kind": "notes"}, {"kind": "world", "on": false}],
        }}));
        let kinds = |name, main, there: &[&str]| {
            let (own, visiting) = shown(&stored.displays, name, main, there, Switches::default());
            let visiting: Vec<_> = visiting.iter().map(|(home, e)| (*home, e.kind)).collect();
            (own.iter().map(|e| e.kind).collect::<Vec<_>>(), visiting)
        };
        let both = ["eDP-1", "HDMI-1"];
        assert_eq!(kinds("eDP-1", true, &both), (vec![Kind::Clock], vec![]));
        assert_eq!(
            kinds("eDP-1", true, &["eDP-1"]),
            (vec![Kind::Clock], vec![("HDMI-1", Kind::Notes)])
        );
        // Back again.
        assert_eq!(
            kinds("HDMI-1", false, &both),
            (vec![Kind::Clock, Kind::Notes], vec![])
        );
        // A name that nothing was saved for shows what is away.
        assert_eq!(kinds("DP-7", true, &["DP-7"]).1.len(), 2);
        assert_eq!(kinds("DP-7", false, &["eDP-1", "DP-7"]).1, []);
    }
}
