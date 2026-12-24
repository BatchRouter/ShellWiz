//! State shared by the desktop and panel. Window enumeration and indexed searches
//! never run in the event loop. Only the newest accepted search reaches the view.
use crate::{
    catalog::{self, Entry, Kind},
    sunset::NativeIcon,
    tasks::{self, Task},
};
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::{
    collections::HashMap,
    fs,
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

const PREFS_REFRESH: Duration = Duration::from_millis(750);
static NEXT_PREFS_TEMP: AtomicU64 = AtomicU64::new(0);

mod actions;
mod loading;
use loading::{Event, default_pins, stored_defaults};
mod preferences;
use preferences::{DesktopSettings, PinEdit, PreferenceEdits, Preferences, StoredPin, config_path};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum StartMark {
    #[default]
    Tiles,
    Spark,
    Wiz,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum SearchStyle {
    #[default]
    Box,
    Icon,
    Hidden,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub left: bool,
    pub start_mark: StartMark,
    pub search: SearchStyle,
    pub show_pins: bool,
    pub sunset_icons: bool,
    pub replace_taskbar: bool,
    pub show_date: bool,
    pub clock_12h: bool,
    pub desktop_clock: bool,
    pub desktop_shortcuts: bool,
    pub storage: bool,
    /// Widgets for the processor, memory and network.
    pub desktop_system: bool,
    pub desktop_calendar: bool,
    /// Draws the desktop on systems that have one of their own.
    pub own_desktop: bool,
    pub desktop_files: bool,
    /// The person's own picture instead of a Wiz wallpaper.
    pub own_picture: bool,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            left: false,
            start_mark: StartMark::Tiles,
            search: SearchStyle::Box,
            show_pins: true,
            sunset_icons: true,
            replace_taskbar: true,
            show_date: true,
            clock_12h: false,
            desktop_clock: true,
            desktop_shortcuts: true,
            storage: true,
            desktop_system: true,
            desktop_calendar: false,
            own_desktop: true,
            desktop_files: true,
            own_picture: true,
        }
    }
}

impl Appearance {
    // All wallpaper state travels in one small window message. Collapsing
    // repeated updates cannot leave the other process with a stale checkbox.
    pub fn wallpaper_message(self, theme: usize) -> usize {
        0x100
            | theme.min(2)
            | (usize::from(self.desktop_clock) << 2)
            | (usize::from(self.desktop_shortcuts) << 3)
            | (usize::from(self.storage) << 4)
            | (usize::from(self.clock_12h) << 5)
            | (usize::from(self.sunset_icons) << 6)
            | self.more_bits()
    }
    /// Windows does not draw these yet, and its messages have no room for them.
    fn more_bits(self) -> usize {
        if cfg!(windows) {
            return 0;
        }
        (usize::from(self.desktop_files) << 9)
            | (usize::from(self.own_picture) << 10)
            | (usize::from(self.desktop_system) << 11)
            | (usize::from(self.desktop_calendar) << 12)
    }
    pub fn apply_wallpaper_message(&mut self, value: usize) -> usize {
        self.desktop_clock = value & 4 != 0;
        self.desktop_shortcuts = value & 8 != 0;
        self.storage = value & 16 != 0;
        self.clock_12h = value & 32 != 0;
        self.sunset_icons = value & 64 != 0;
        if cfg!(not(windows)) {
            self.desktop_files = value & 0x200 != 0;
            self.own_picture = value & 0x400 != 0;
            self.desktop_system = value & 0x800 != 0;
            self.desktop_calendar = value & 0x1000 != 0;
        }
        (value & 3).min(2)
    }
}

pub struct View<'a> {
    pub appearance: Appearance,
    pub apps: &'a [Entry],
    pub places: &'a [Entry],
    pub pins: &'a [Entry],
    pub taskbar_pins: Option<&'a [Entry]>,
    pub files: &'a [Entry],
    pub tasks: &'a [Task],
    pub active: isize,
    pub icons: &'a HashMap<isize, NativeIcon>,
    pub app_icons: &'a HashMap<PathBuf, NativeIcon>,
    pub shortcut_ids: &'a HashMap<PathBuf, &'static str>,
    pub hotkey: &'a str,
    pub clock: &'a str,
    pub date: &'a str,
    pub panel: Panel,
    pub session: bool,
    pub shared: bool,
    pub status: Option<&'a str>,
    pub searching: bool,
    pub file_search: bool,
}
#[derive(Clone, Debug)]
pub enum Action {
    Notifications,
    WindowsTray,
    KeyWiz,
    SnapLayouts,
    Multitasking,
    Toggle,
    Dismiss,
    Launch(Entry),
    Copy(String),
    Pin(Entry),
    MovePin(usize, usize),
    WindowGroup(String, f32),
    TaskMenu(String, f32, Option<(isize, u32)>),
    WindowOp(crate::tasks::ops::Op, isize, u32),
    CloseGroup(Vec<(isize, u32)>),
    Task(isize),
    MinimizeAll,
    Exit,
    Settings,
    SettingsPage(&'static str),
    Session,
    Quick,
    Network,
    Mixer,
    TrayApps,
    Shortcuts,
    Calendar,
    /// Windows draws its snap picker in a separate native window.
    #[cfg(not(windows))]
    Snap(crate::layouts::Command),
    #[cfg(not(windows))]
    Power(crate::power_menu::Power),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Notifications,
    Closed,
    Windows,
    Previews,
    TaskMenu,
    Start,
    Settings,
    Confirm,
    Quick,
    Network,
    Mixer,
    TrayApps,
    Shortcuts,
    Calendar,
    #[cfg(not(windows))]
    Snap,
}

pub struct Model {
    pub shell_mode: crate::replacement::Status,
    pub signin: Option<shellwiz::signin::SignInStatus>,
    pub settings: wiz_ui::settings::SettingsState,
    pub theme_error: Option<String>,
    pub apps: Vec<Entry>,
    pub places: Vec<Entry>,
    pub pins: Vec<Entry>,
    taskbar_pins: Option<Vec<Entry>>,
    pub files: Vec<Entry>,
    pub tasks: Vec<Task>,
    pub active: isize,
    pub icons: HashMap<isize, NativeIcon>,
    pub searching: bool,
    pub file_search: bool,
    pub indexed: bool,
    pub theme: usize,
    pub appearance: Appearance,
    pub loaded: bool,
    pub icons_loaded: bool,
    pub status: Option<(String, Instant)>,
    pub clock: String,
    pub date: String,
    pub long_date: String,
    pub panel: Panel,
    pub session: bool,
    pub shared: bool,
    pub hotkey: String,
    pub notifications: crate::notices::History,
    pub app_icons: HashMap<PathBuf, NativeIcon>,
    shortcut_ids: HashMap<PathBuf, &'static str>,
    event_rx: Receiver<Event>,
    query_tx: Sender<(u64, String)>,
    query_id: u64,
    latest: Arc<AtomicU64>,
    last_query: String,
    prefs_bytes: Option<Vec<u8>>,
    saved_settings: DesktopSettings,
    next_prefs_refresh: Instant,
    pin_edits: Vec<PinEdit>,
    save_when_loaded: bool,
    persist: bool,
}
pub const DEFAULT_BAR_PINS: usize = 6;

#[cfg(test)]
mod tests;
