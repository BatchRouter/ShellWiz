//! What ShellWiz shows instead of the system's background: a plain color, the
//! pictures of a folder in turn, or a picture for each display. Saved in
//! `wallpaper.json`.
use crate::wallpapers::Kind;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Mode {
    /// The picture that the system's settings name.
    #[default]
    System,
    Color,
    Folder,
    Displays,
    /// One of the pictures that we draw.
    Ours,
    /// A video over one of the others, which stays behind it.
    Video,
}

const MODES: [(Mode, &str); 6] = [
    (Mode::System, "system"),
    (Mode::Color, "color"),
    (Mode::Folder, "folder"),
    (Mode::Displays, "displays"),
    (Mode::Ours, "ours"),
    (Mode::Video, "video"),
];

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Own {
    pub mode: Mode,
    pub color: [u8; 3],
    /// Which of ours, for `Mode::Ours`.
    pub ours: Kind,
    pub folder: Option<PathBuf>,
    /// How long each picture of the folder stays.
    pub minutes: u32,
    /// By the name of the connector.
    pub displays: BTreeMap<String, PathBuf>,
    /// The lock screen shows a soft copy.
    pub lock: bool,
    /// The video, for `Mode::Video`.
    pub video: Option<PathBuf>,
    /// What was shown before the video, and is shown when it cannot be.
    pub before: Mode,
    /// Whether the video stands still on battery.
    pub battery: bool,
}

impl Default for Own {
    fn default() -> Self {
        Self {
            mode: Mode::System,
            color: [30, 58, 95],
            ours: Kind::Silk,
            folder: None,
            minutes: 30,
            displays: BTreeMap::new(),
            lock: true,
            video: None,
            before: Mode::System,
            battery: true,
        }
    }
}

impl Own {
    /// Every part is read on its own, so one broken part costs only itself.
    pub fn read(value: &Value) -> Self {
        let first = Self::default();
        let text = |name: &str| value.get(name).and_then(Value::as_str);
        let named = |key: &str| MODES.into_iter().find(|(_, id)| text(key) == Some(id));
        let mode = named("mode");
        let before = named("before").filter(|(mode, _)| *mode != Mode::Video);
        let color = value
            .get("color")
            .and_then(|color| serde_json::from_value(color.clone()).ok());
        let minutes = value.get("minutes").and_then(Value::as_u64);
        let displays = value.get("displays").and_then(Value::as_object);
        Self {
            mode: mode.map_or(first.mode, |(mode, _)| mode),
            color: color.unwrap_or(first.color),
            ours: text("ours").map_or(first.ours, Kind::read),
            folder: text("folder").map(PathBuf::from),
            minutes: minutes.map_or(first.minutes, |minutes| minutes.clamp(1, 10_080) as u32),
            displays: displays
                .into_iter()
                .flatten()
                .filter_map(|(name, path)| Some((name.clone(), path.as_str()?.into())))
                .collect(),
            lock: value
                .get("lock")
                .and_then(Value::as_bool)
                .unwrap_or(first.lock),
            video: text("video").map(PathBuf::from),
            before: before.map_or(first.before, |(mode, _)| mode),
            battery: value
                .get("on_battery_stop")
                .and_then(Value::as_bool)
                .unwrap_or(first.battery),
        }
    }

    pub fn json(&self) -> Value {
        let id = |wanted| {
            let found = MODES.into_iter().find(|(mode, _)| *mode == wanted);
            found.map(|(_, id)| id)
        };
        json!({
            "mode": id(self.mode),
            "video": self.video.as_ref().and_then(|video| video.to_str()),
            "before": id(self.before),
            "on_battery_stop": self.battery,
            "color": self.color,
            "ours": self.ours.name().to_ascii_lowercase(),
            "folder": self.folder.as_ref().and_then(|folder| folder.to_str()),
            "minutes": self.minutes,
            "lock": self.lock,
            "displays": self
                .displays
                .iter()
                .filter_map(|(name, path)| Some((name.clone(), json!(path.to_str()?))))
                .collect::<serde_json::Map<_, _>>(),
        })
    }

    /// What the pictures are drawn by. A video has one of the others behind it.
    pub fn still(&self) -> Mode {
        match self.mode {
            Mode::Video => self.before,
            mode => mode,
        }
    }

    pub fn load() -> Self {
        let bytes = path().and_then(|path| fs::read(path).ok());
        let value = bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok());
        value.map_or_else(Self::default, |value| Self::read(&value))
    }

    pub fn store(&self) -> Result<(), String> {
        let path = path().ok_or("There is no folder for settings.")?;
        crate::widgets::replace(&path, format!("{:#}", self.json()).as_bytes())
            .map_err(|error| format!("The background could not be saved: {error}"))
    }
}

pub fn path() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join("wallpaper.json"))
}

/// The pictures of a folder, by name.
pub fn pictures_in(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_picture(path) && path.is_file())
        .collect();
    found.sort_unstable();
    found
}

pub fn is_picture(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            ["jpg", "jpeg", "png"]
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known))
        })
}

pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_secs())
}

/// Which of the folder's pictures is up. It follows the clock, so that a new
/// start goes on where it was.
pub fn turn(pictures: &[PathBuf], minutes: u32, seconds: u64) -> Option<&PathBuf> {
    let turn = seconds / (u64::from(minutes.max(1)) * 60);
    pictures.get((turn % pictures.len().max(1) as u64) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_broken_part_does_not_cost_the_others() {
        let found = Own::read(&json!({
            "mode": "folder", "color": "red", "folder": "/a", "minutes": 0,
            "displays": {"eDP-1": "/b.png", "HDMI-1": 4},
        }));
        assert_eq!(found.mode, Mode::Folder);
        assert_eq!(found.color, Own::default().color);
        assert_eq!(found.minutes, 1);
        assert_eq!(found.displays.len(), 1);
        let again = Own::read(&found.json());
        assert_eq!(again, found);
        assert_eq!(Own::read(&json!("x")), Own::default());
        let dunes = Own::read(&json!({"mode": "ours", "ours": "dunes"}));
        assert_eq!((dunes.mode, dunes.ours), (Mode::Ours, Kind::Dunes));
        assert_eq!(Own::read(&dunes.json()), dunes);
        // A picture from a later version.
        assert_eq!(Own::read(&json!({"ours": "reef"})).ours, Kind::Silk);
    }

    #[test]
    fn a_video_keeps_what_was_there_before() {
        let found = Own::read(&json!({
            "mode": "video", "before": "color", "video": "/a.webm", "on_battery_stop": false,
        }));
        assert_eq!((found.mode, found.still()), (Mode::Video, Mode::Color));
        assert!(!found.battery);
        assert_eq!(Own::read(&found.json()), found);
        // It never stands behind itself.
        let twice = Own::read(&json!({"mode": "video", "before": "video"}));
        assert_eq!(twice.still(), Mode::System);
        assert!(twice.battery);
    }

    #[test]
    fn the_folder_takes_turns() {
        let pictures: Vec<PathBuf> = ["a", "b", "c"].map(PathBuf::from).to_vec();
        let at = |seconds| turn(&pictures, 10, seconds).unwrap().to_str();
        assert_eq!(at(0), Some("a"));
        assert_eq!(at(599), Some("a"));
        assert_eq!(at(600), Some("b"));
        assert_eq!(at(1800), Some("a"));
        assert_eq!(turn(&[], 10, 5), None);
    }
}
