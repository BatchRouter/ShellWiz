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
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

mod actions;
pub mod folders;
use folders::{Folder, FolderEdit};
mod loading;
use loading::{Event, default_pins, stored_defaults};
mod options;
#[cfg(any(target_os = "linux", windows))]
pub use options::CornerWait;
pub use options::TouchTargets;
pub use options::{
    Appearance, BarPosition, BarShape, BarSize, BatteryText, Brightness, Grouping, HideBar,
    Launcher, Room, SearchStyle, StartMark, StartSize, TextSize,
};
#[cfg(target_os = "linux")]
pub use options::{IconSize, IconSort};
#[cfg(target_os = "linux")]
pub use options::{LockNotes, NewWindows};
mod preferences;
use preferences::{DesktopSettings, PinEdit, PreferenceEdits, Preferences, StoredPin, config_path};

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
    /// Shows or hides the keys on the screen.
    ScreenKeys,
    Notifications,
    WindowsTray,
    KeyWiz,
    SnapLayouts,
    Multitasking,
    Toggle,
    /// The keyboard goes to the taskbar.
    Taskbar,
    /// The keyboard goes to the icons on the desktop.
    #[cfg(target_os = "linux")]
    DesktopKeys,
    Dismiss,
    Launch(Entry),
    /// Opens these files in an app.
    #[cfg(target_os = "linux")]
    OpenWith(Entry, Vec<PathBuf>),
    /// Starts one of an app's own tasks.
    #[cfg(target_os = "linux")]
    AppTask(Entry, String),
    Copy(String),
    /// The light look, or the dark one.
    Light(bool),
    /// Goes to where this app can be removed, which asks first.
    #[cfg(any(windows, target_os = "linux"))]
    Uninstall(Entry),
    /// On other systems an app asks for the rights itself.
    #[cfg(windows)]
    OpenAsAdmin(Entry),
    Pin(Entry),
    MovePin(usize, usize),
    WindowGroup(String, f32),
    TaskMenu(String, f32, Option<(isize, u32)>),
    WindowOp(crate::tasks::ops::Op, isize, u32),
    CloseGroup(Vec<(isize, u32)>),
    Task(isize),
    MinimizeAll,
    /// All open windows and workspaces at once.
    #[cfg(target_os = "linux")]
    Overview,
    /// Puts all open windows beside each other.
    TileAll,
    /// Takes that back.
    TileUndo,
    /// Sets of windows, and rules for how windows open.
    Windows(crate::window_sets::Wish),
    Exit,
    Settings,
    SettingsPage(&'static str),
    /// A page, and what to point at there.
    SettingsOption(&'static str, crate::mark::Place),
    Session,
    Quick,
    Network,
    Mixer,
    TrayApps,
    Shortcuts,
    Calendar,
    /// The last things that were copied.
    Clipboard,
    /// Emoji and other signs to type.
    Emoji,
    /// The panel of the drive and in-use signs.
    #[cfg(target_os = "linux")]
    Signs,
    /// The file manager.
    Files,
    TaskManager,
    Mute,
    Snap(crate::layouts::Command),
    #[cfg(not(windows))]
    Power(crate::power_menu::Power),
    /// Start, with the choices for the power opened.
    #[cfg(not(windows))]
    PowerMenu,
    #[cfg(target_os = "linux")]
    Deed(crate::deeds::Deed),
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
    Clipboard,
    #[cfg(target_os = "linux")]
    Emoji,
    #[cfg(target_os = "linux")]
    Signs,
    #[cfg(not(windows))]
    Snap,
}

pub struct Model {
    pub shell_mode: crate::replacement::Status,
    pub signin: Option<shellwiz::signin::SignInStatus>,
    pub settings: wiz_ui::settings::SettingsState,
    pub theme_error: Option<String>,
    #[cfg(windows)]
    pub(crate) window_style: crate::pages::window_style::Settings,
    pub apps: Vec<Entry>,
    pub places: Vec<Entry>,
    pub pins: Vec<Entry>,
    /// Which pinned apps Start shows together.
    pub(crate) folders: Arc<Vec<Folder>>,
    taskbar_pins: Option<Vec<Entry>>,
    pub files: Vec<Entry>,
    pub tasks: Vec<Task>,
    /// Whether `tasks` was read already.
    pub tasks_known: bool,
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
    /// How many indexes had been made when it was asked.
    lists_made: u64,
    prefs_bytes: Option<Vec<u8>>,
    saved_settings: DesktopSettings,
    prefs_file: Option<wiz_ui::watch::Files>,
    /// The saved settings are to be read again.
    prefs_due: bool,
    pin_edits: Vec<PinEdit>,
    save_when_loaded: bool,
    persist: bool,
}
pub const DEFAULT_BAR_PINS: usize = 6;

pub(crate) fn lock_profile(path: &Path) -> io::Result<fs::File> {
    let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    // Lock a separate file so replacing the profile does not replace the lock.
    // Dropping the handle releases it, including when a process exits mid-save.
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    Ok(lock)
}

#[cfg(test)]
mod tests;
