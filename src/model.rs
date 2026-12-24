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
#[derive(Clone, Serialize, Deserialize)]
struct StoredPin {
    label: String,
    path: PathBuf,
    kind: String,
}

impl From<&Entry> for StoredPin {
    fn from(entry: &Entry) -> Self {
        Self {
            label: entry.label.clone(),
            path: entry.path.clone(),
            kind: format!("{:?}", entry.kind),
        }
    }
}

impl StoredPin {
    fn entry(&self) -> Option<Entry> {
        let kind = match self.kind.as_str() {
            "App" => Kind::App,
            "File" => Kind::File,
            "Folder" => Kind::Folder,
            _ => return None,
        };
        let entry = Entry {
            label: if self.label == "Files" && self.path.ends_with("explorer.exe") {
                "FileWiz".into()
            } else {
                self.label.clone()
            },
            path: self.path.clone(),
            kind,
        };
        catalog::valid_path(&entry).then_some(entry)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Preferences {
    pins: Vec<StoredPin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    taskbar_pins: Option<Vec<StoredPin>>,
    #[serde(default)]
    indexed: Option<bool>,
    #[serde(default)]
    theme: usize,
    #[serde(default)]
    appearance: Appearance,
}

impl Preferences {
    fn taskbar_entries(&self) -> Option<Vec<Entry>> {
        self.taskbar_pins.as_ref().map(|list| {
            list.iter()
                .filter_map(StoredPin::entry)
                .filter(|e| e.kind == Kind::App)
                .collect()
        })
    }
    fn store(&self, path: &Path) -> io::Result<Vec<u8>> {
        let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let bytes = serde_json::to_vec_pretty(self)?;
        let (tmp, mut handle) = loop {
            let id = NEXT_PREFS_TEMP.fetch_add(1, Ordering::Relaxed);
            let tmp = path.with_extension(format!("{}-{id}.tmp", std::process::id()));
            match fs::File::create_new(&tmp) {
                Ok(handle) => break (tmp, handle),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        };
        let result = handle.write_all(&bytes).and_then(|_| handle.sync_data());
        drop(handle);
        let finish = result.and_then(|_| fs::rename(&tmp, path));
        if finish.is_err() {
            let _ = fs::remove_file(tmp);
        }
        finish.map(|()| bytes)
    }

    fn load(path: &Path) -> io::Result<Option<Vec<u8>>> {
        match fs::read(path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    fn entries(&self) -> Vec<Entry> {
        self.pins.iter().filter_map(StoredPin::entry).collect()
    }

    fn settings(&self) -> DesktopSettings {
        DesktopSettings {
            indexed: self.indexed.unwrap_or(true),
            theme: self.theme.min(2),
            appearance: self.appearance,
        }
    }

    fn update(path: &Path, edits: &PreferenceEdits<'_>) -> io::Result<(Self, Vec<u8>)> {
        let parent = path.parent().ok_or(ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        // Lock a separate file so replacing desktop.json does not replace the lock.
        // Dropping the handle releases it, including when a process exits mid-save.
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path.with_extension("lock"))?;
        lock.lock()?;
        let mut latest = Self::load(path)?
            .and_then(|bytes| serde_json::from_slice::<Self>(&bytes).ok())
            .unwrap_or_else(|| Self {
                pins: stored_defaults(edits.apps),
                ..Self::default()
            });
        let settings = latest.settings().with_changes(edits.before, edits.after);
        latest.indexed = Some(settings.indexed);
        latest.theme = settings.theme;
        latest.appearance = settings.appearance;
        for edit in edits.pins {
            edit.apply(&mut latest, edits.apps);
        }
        let bytes = latest.store(path)?;
        Ok((latest, bytes))
    }
}

fn config_path() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|directory| directory.join("desktop.json"))
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DesktopSettings {
    indexed: bool,
    theme: usize,
    appearance: Appearance,
}

impl DesktopSettings {
    fn with_changes(self, before: Self, after: Self) -> Self {
        fn choose<T: Copy + Eq>(stored: T, before: T, after: T) -> T {
            if before == after { stored } else { after }
        }
        macro_rules! field {
            ($name:ident) => {
                choose(
                    self.appearance.$name,
                    before.appearance.$name,
                    after.appearance.$name,
                )
            };
        }
        Self {
            indexed: choose(self.indexed, before.indexed, after.indexed),
            theme: choose(self.theme, before.theme, after.theme),
            appearance: Appearance {
                left: field!(left),
                start_mark: field!(start_mark),
                search: field!(search),
                show_pins: field!(show_pins),
                sunset_icons: field!(sunset_icons),
                replace_taskbar: field!(replace_taskbar),
                show_date: field!(show_date),
                clock_12h: field!(clock_12h),
                desktop_clock: field!(desktop_clock),
                desktop_shortcuts: field!(desktop_shortcuts),
                storage: field!(storage),
                desktop_system: field!(desktop_system),
                desktop_calendar: field!(desktop_calendar),
                own_desktop: field!(own_desktop),
                desktop_files: field!(desktop_files),
                own_picture: field!(own_picture),
            },
        }
    }
}

struct PreferenceEdits<'a> {
    before: DesktopSettings,
    after: DesktopSettings,
    pins: &'a [PinEdit],
    apps: &'a [Entry],
}

enum PinEdit {
    Taskbar(StoredPin, bool),
    Add(StoredPin),
    Remove(PathBuf),
    Move {
        path: PathBuf,
        anchor: PathBuf,
        after: bool,
    },
    Reset,
}

impl PinEdit {
    fn apply(&self, prefs: &mut Preferences, apps: &[Entry]) {
        let pins = &mut prefs.pins;
        match self {
            Self::Taskbar(pin, add) => {
                let bar = prefs.taskbar_pins.get_or_insert_with(|| {
                    pins.iter()
                        .filter(|pin| pin.kind == "App")
                        .take(DEFAULT_BAR_PINS)
                        .cloned()
                        .collect()
                });
                if *add {
                    if !bar.iter().any(|other| other.path == pin.path) {
                        bar.push(pin.clone());
                    }
                } else {
                    bar.retain(|other| other.path != pin.path);
                }
            }
            Self::Add(pin) => {
                if !pins.iter().any(|other| other.path == pin.path) {
                    pins.push(pin.clone());
                }
            }
            Self::Remove(path) => pins.retain(|pin| pin.path != *path),
            Self::Move {
                path,
                anchor,
                after,
            } => {
                let source = pins.iter().position(|pin| pin.path == *path);
                let target = pins.iter().position(|pin| pin.path == *anchor);
                if let (Some(source), Some(target)) = (source, target)
                    && source != target
                {
                    let pin = pins.remove(source);
                    let anchor_index = target - usize::from(source < target);
                    pins.insert(anchor_index + usize::from(*after), pin);
                }
            }
            Self::Reset => {
                *pins = stored_defaults(apps);
                prefs.taskbar_pins = None;
            }
        }
    }
}

enum Event {
    Apps(Vec<Entry>, Vec<Entry>, bool),
    Tasks(Vec<Task>),
    AppArtwork(PathBuf, Option<&'static str>, Option<egui::ColorImage>),
    IconsLoaded,
    Results(u64, Result<Vec<Entry>, String>),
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

fn default_pins(apps: &[Entry]) -> Vec<Entry> {
    let mut pins: Vec<Entry> = Vec::new();
    let named = |pins: &mut Vec<Entry>, labels: &[&str]| {
        for label in labels {
            if let Some(e) = apps.iter().find(|e| e.label.eq_ignore_ascii_case(label))
                && !pins.contains(e)
            {
                pins.push(e.clone());
            }
        }
    };
    named(
        &mut pins,
        &[
            "SearchWiz",
            "SpaceWiz",
            "ZipWiz",
            "FileWiz",
            "KeyWiz",
            "CopyWiz",
        ],
    );
    #[cfg(target_os = "linux")]
    let has_files = pins.iter().any(|pin| pin.label == "FileWiz");
    // Linux names its browser, file manager and editor differently on each
    // desktop, so ask which ones this computer uses.
    #[cfg(target_os = "linux")]
    for app in catalog::default_apps(apps) {
        if !pins.contains(&app) && !(catalog::is_file_manager(&app) && has_files) {
            pins.push(app);
        }
    }
    named(
        &mut pins,
        &[
            "File Explorer",
            "Notepad",
            "Calculator",
            "Google Chrome",
            "Paint",
            "Visual Studio Code",
            "Task Manager",
            "Windows Terminal",
            "Settings",
            "Microsoft Edge",
            "Terminal",
            "Windows PowerShell",
            "Photos",
            "Clock",
            "Snipping Tool",
        ],
    );
    // Places already has a permanent row. Keep manually pinned folders, but
    // don't duplicate it in the default grid for new profiles.
    pins.truncate(12);
    pins
}
fn stored_defaults(apps: &[Entry]) -> Vec<StoredPin> {
    default_pins(apps).iter().map(StoredPin::from).collect()
}
fn async_sources(
    ctx: &egui::Context,
    session: bool,
    wallpaper: bool,
    verify: bool,
    capture: bool,
    latest: Arc<AtomicU64>,
) -> (Receiver<Event>, Sender<(u64, String)>) {
    let (tx, rx) = mpsc::channel();
    let (qtx, qrx) = mpsc::channel::<(u64, String)>();
    if !wallpaper && !capture {
        let tx = tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            loop {
                let tasks = tasks::scan();
                if tx.send(Event::Tasks(tasks)).is_err() {
                    break;
                }
                ctx.request_repaint();
                std::thread::sleep(Duration::from_millis(if session { 550 } else { 850 }));
            }
        });
    }
    {
        let tx = tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if capture {
                let apps = [
                    "FileWiz",
                    "SearchWiz",
                    "SpaceWiz",
                    "KeyWiz",
                    "ZipWiz",
                    "CopyWiz",
                    "Notepad",
                    "Calculator",
                    "Paint",
                    "Task Manager",
                    "Windows Terminal",
                    "Settings",
                ]
                .into_iter()
                .map(|label| Entry {
                    label: label.to_owned(),
                    path: PathBuf::from(format!("fixture-{label}.exe")),
                    kind: Kind::App,
                })
                .collect();
                let places = ["Home", "Documents", "Downloads", "Pictures"]
                    .into_iter()
                    .map(|label| Entry {
                        label: label.to_owned(),
                        path: PathBuf::from(label),
                        kind: Kind::Folder,
                    })
                    .collect();
                let _ = tx.send(Event::Apps(apps, places, false));
                let _ = tx.send(Event::IconsLoaded);
                ctx.request_repaint();
                return;
            }
            let mut apps = catalog::apps();
            for entry in &mut apps {
                if entry.label == "File Explorer" {
                    entry.label = "FileWiz".into();
                }
            }
            apps.sort_by_key(|e| e.label.to_lowercase());
            let places = catalog::places();
            let paths: Vec<_> = apps
                .iter()
                .filter(|e| e.label != "FileWiz")
                .map(|e| e.path.clone())
                .collect();
            let _ = tx.send(Event::Apps(apps, places, catalog::file_search_available()));
            ctx.request_repaint();
            if !wallpaper {
                for (i, path) in paths.into_iter().enumerate() {
                    let (shortcut_id, icon) = tasks::entry_artwork(&path);
                    if (shortcut_id.is_some() || icon.is_some())
                        && tx.send(Event::AppArtwork(path, shortcut_id, icon)).is_err()
                    {
                        break;
                    }
                    if i % 20 == 0 {
                        ctx.request_repaint()
                    }
                }
                let _ = tx.send(Event::IconsLoaded);
                ctx.request_repaint();
            }
        });
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let mut cache = std::collections::VecDeque::<(String, Instant, Vec<Entry>)>::new();
        while let Ok((mut generation, mut text)) = qrx.recv() {
            while let Ok((g, q)) = qrx.recv_timeout(Duration::from_millis(100)) {
                generation = g;
                text = q;
            }
            if text.is_empty() {
                continue;
            }
            let obsolete = || latest.load(Ordering::Acquire) != generation;
            if obsolete() {
                continue;
            }
            let result = if verify && !text.eq_ignore_ascii_case("spacewiz.exe") {
                Ok(Vec::new())
            } else if let Some((_, _, hits)) = cache
                .iter()
                .rev()
                .find(|(q, at, _)| q == &text && at.elapsed().as_secs() < 15)
            {
                Ok(hits.clone())
            } else {
                let result = catalog::search_files(&text, obsolete);
                if let Ok(hits) = &result {
                    cache.push_back((text, Instant::now(), hits.clone()));
                    if cache.len() > 24 {
                        cache.pop_front();
                    }
                }
                result
            };
            if tx.send(Event::Results(generation, result)).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    (rx, qtx)
}

impl Model {
    pub fn new(ctx: &egui::Context, session: bool, wallpaper: bool, verify: bool) -> Self {
        let (prefs, prefs_bytes) = (!verify)
            .then(config_path)
            .flatten()
            .and_then(|path| Preferences::load(&path).ok().flatten())
            .and_then(|bytes| {
                serde_json::from_slice::<Preferences>(&bytes)
                    .ok()
                    .map(|prefs| (prefs, Some(bytes)))
            })
            .unwrap_or_default();
        let saved_settings = prefs.settings();
        let latest = Arc::new(AtomicU64::new(0));
        let capture = std::env::args().nth(1).as_deref() == Some("--render");
        let (event_rx, query_tx) =
            async_sources(ctx, session, wallpaper, verify, capture, latest.clone());
        Self {
            settings: wiz_ui::settings::SettingsState::on_page("themes"),
            shell_mode: Default::default(),
            signin: None,
            theme_error: None,
            event_rx,
            query_tx,
            query_id: 0,
            latest,
            prefs_bytes,
            saved_settings,
            next_prefs_refresh: Instant::now(),
            pin_edits: Vec::new(),
            save_when_loaded: false,
            theme: saved_settings.theme,
            appearance: saved_settings.appearance,
            loaded: false,
            icons_loaded: false,
            last_query: String::new(),
            apps: vec![],
            places: vec![],
            pins: prefs.entries(),
            taskbar_pins: prefs.taskbar_entries(),
            files: vec![],
            tasks: vec![],
            active: 0,
            icons: HashMap::new(),
            searching: false,
            file_search: false,
            indexed: saved_settings.indexed,
            status: None,
            clock: String::new(),
            date: String::new(),
            long_date: String::new(),
            panel: Panel::Closed,
            session,
            shared: false,
            hotkey: String::new(),
            notifications: Default::default(),
            app_icons: HashMap::new(),
            shortcut_ids: HashMap::new(),
            persist: !verify,
        }
    }
    pub fn view(&self) -> View<'_> {
        View {
            appearance: self.appearance,
            apps: &self.apps,
            places: &self.places,
            pins: &self.pins,
            taskbar_pins: self.taskbar_pins.as_deref(),
            files: &self.files,
            tasks: &self.tasks,
            active: self.active,
            icons: &self.icons,
            hotkey: &self.hotkey,
            app_icons: &self.app_icons,
            shortcut_ids: &self.shortcut_ids,
            clock: &self.clock,
            date: &self.date,
            panel: self.panel,
            session: self.session,
            shared: self.shared,
            status: self.status.as_ref().map(|(s, _)| s.as_str()),
            searching: self.searching,
            file_search: self.file_search && self.indexed,
        }
    }
    pub fn message(&mut self, s: impl Into<String>) {
        let s = s.into();
        self.notifications.push(&s, &self.clock);
        self.status = Some((s, Instant::now() + Duration::from_secs(5)));
    }
    pub fn choose_colors(&mut self, ctx: &egui::Context, choice: Option<wiz_ui::Product>) {
        if self.persist
            && let Err(error) = wiz_ui::theme::write(choice)
        {
            self.theme_error = Some(format!("Couldn’t save colors. {error}"));
            return;
        }
        self.theme_error = None;
        wiz_ui::theme::apply(ctx, wiz_ui::Product::ShellWiz, choice);
    }

    pub fn choose_animations(&mut self, ctx: &egui::Context, on: bool) {
        self.theme_error = if self.persist {
            wiz_ui::theme::write_animations(ctx, on)
                .err()
                .map(|error| format!("Couldn’t save the choice. {error}"))
        } else {
            None
        };
    }

    fn desktop_settings(&self) -> DesktopSettings {
        DesktopSettings {
            indexed: self.indexed,
            theme: self.theme,
            appearance: self.appearance,
        }
    }

    fn apply_settings(&mut self, settings: DesktopSettings) {
        self.indexed = settings.indexed;
        self.theme = settings.theme;
        self.appearance = settings.appearance;
        if !self.indexed {
            self.query("");
        }
    }

    fn refresh_preferences(&mut self, ctx: &egui::Context) {
        if !self.persist || !(self.shared || self.session) {
            return;
        }
        let now = Instant::now();
        if now < self.next_prefs_refresh {
            ctx.request_repaint_after(self.next_prefs_refresh - now);
            return;
        }
        self.next_prefs_refresh = now + PREFS_REFRESH;
        ctx.request_repaint_after(PREFS_REFRESH);

        let Some(bytes) = config_path().and_then(|path| Preferences::load(&path).ok().flatten())
        else {
            return;
        };
        if self.prefs_bytes.as_ref() == Some(&bytes) {
            return;
        }
        let Ok(mut prefs) = serde_json::from_slice::<Preferences>(&bytes) else {
            return;
        };
        let saved = prefs.settings();
        let settings = saved.with_changes(self.saved_settings, self.desktop_settings());
        for edit in &self.pin_edits {
            edit.apply(&mut prefs, &self.apps);
        }
        self.prefs_bytes = Some(bytes);
        self.saved_settings = saved;
        self.pins = prefs.entries();
        self.taskbar_pins = prefs.taskbar_entries();
        self.apply_settings(settings);
    }

    pub fn save(&mut self) {
        if !self.persist {
            return;
        }
        if !self.loaded {
            // Catalog discovery supplies the initial pins before the first save.
            self.save_when_loaded = true;
            return;
        }
        let after = self.desktop_settings();
        if after == self.saved_settings && self.pin_edits.is_empty() {
            return;
        }
        let Some(path) = config_path() else { return };
        let edits = PreferenceEdits {
            before: self.saved_settings,
            after,
            pins: &self.pin_edits,
            apps: &self.apps,
        };
        match Preferences::update(&path, &edits) {
            Ok((prefs, bytes)) => {
                self.saved_settings = prefs.settings();
                self.prefs_bytes = Some(bytes);
                self.pin_edits.clear();
                self.pins = prefs.entries();
                self.taskbar_pins = prefs.taskbar_entries();
                self.apply_settings(self.saved_settings);
            }
            Err(_) => self.message("Couldn’t save your desktop preferences."),
        }
    }

    fn save_pin_edit(&mut self, edit: PinEdit) {
        if self.persist {
            self.pin_edits.push(edit);
            self.save();
        }
    }

    pub fn reset_pins(&mut self) {
        self.taskbar_pins = None;
        self.pins = default_pins(&self.apps);
        self.save_pin_edit(PinEdit::Reset);
    }
    pub fn move_pin(&mut self, from: usize, to: usize) {
        if reorder(&mut self.pins, from, to) {
            let after = from < to;
            let anchor = if after { to - 1 } else { to + 1 };
            self.save_pin_edit(PinEdit::Move {
                path: self.pins[to].path.clone(),
                anchor: self.pins[anchor].path.clone(),
                after,
            });
        }
    }
    pub fn pin_taskbar(&mut self, entry: Entry) {
        if entry.kind != Kind::App || !catalog::valid_path(&entry) {
            return;
        }
        let bar = self.taskbar_pins.get_or_insert_with(|| {
            self.pins
                .iter()
                .filter(|item| item.kind == Kind::App)
                .take(DEFAULT_BAR_PINS)
                .cloned()
                .collect()
        });
        let add = !bar.iter().any(|item| item.path == entry.path);
        let edit = PinEdit::Taskbar(StoredPin::from(&entry), add);
        if add {
            bar.push(entry);
        } else {
            bar.retain(|item| item.path != entry.path);
        }
        self.save_pin_edit(edit);
    }
    pub fn pin(&mut self, entry: Entry) {
        let edit = if let Some(i) = self.pins.iter().position(|p| p.path == entry.path) {
            self.pins.remove(i);
            PinEdit::Remove(entry.path)
        } else {
            let pin = StoredPin::from(&entry);
            self.pins.push(entry);
            PinEdit::Add(pin)
        };
        self.save_pin_edit(edit);
    }
    pub fn query(&mut self, text: &str) {
        let s = text.trim();
        let target = if self.file_search && self.indexed && s.chars().count() >= 2 {
            s
        } else {
            ""
        };
        if target == self.last_query {
            return;
        }
        self.query_id += 1;
        self.latest.store(self.query_id, Ordering::Release);
        self.last_query = target.into();
        self.files.clear();
        self.searching = !target.is_empty();
        let _ = self.query_tx.send((self.query_id, target.into()));
    }
    pub fn poll(&mut self, ctx: &egui::Context, host: isize) {
        self.refresh_preferences(ctx);
        if self
            .status
            .as_ref()
            .is_some_and(|(_, until)| Instant::now() > *until)
        {
            self.status = None
        }
        while let Ok(e) = self.event_rx.try_recv() {
            match e {
                Event::Apps(apps, places, available) => {
                    self.file_search = available;
                    if self.prefs_bytes.is_none() {
                        self.pins = default_pins(&apps)
                    }
                    self.apps = apps;
                    self.places = places;
                    self.loaded = true;
                    if std::mem::take(&mut self.save_when_loaded) {
                        self.save();
                    }
                }
                Event::IconsLoaded => self.icons_loaded = true,
                Event::AppArtwork(path, shortcut_id, image) => {
                    if let Some(id) = shortcut_id {
                        self.shortcut_ids.insert(path.clone(), id);
                    }
                    if let Some(image) = image {
                        self.app_icons
                            .insert(path, NativeIcon::new(Arc::new(image)));
                    }
                }
                Event::Tasks(mut fresh) => {
                    for task in &mut fresh {
                        if let Some(path) = &task.package
                            && let Some(entry) = self.apps.iter().find(|app| {
                                app.path.as_os_str().eq_ignore_ascii_case(path.as_os_str())
                            })
                        {
                            task.app.clone_from(&entry.label);
                            task.package = Some(entry.path.clone());
                        }
                    }
                    // Keep the task strip stable as Windows changes its Z-order.
                    fresh.sort_by_key(|t| {
                        self.tasks
                            .iter()
                            .position(|old| old.id == t.id && old.pid == t.pid)
                            .unwrap_or(usize::MAX)
                    });
                    self.icons.retain(|id, _| {
                        self.tasks.iter().find(|t| t.id == *id).is_some_and(|old| {
                            fresh
                                .iter()
                                .any(|t| t.id == *id && old.pid == t.pid && old.app == t.app)
                        })
                    });
                    for t in &fresh {
                        if let Some(icon) = &t.icon {
                            // An executable's larger source may arrive after the initial window icon.
                            self.icons
                                .entry(t.id)
                                .and_modify(|cached| cached.refresh(icon))
                                .or_insert_with(|| NativeIcon::new(icon.clone()));
                        }
                    }
                    self.tasks = fresh;
                }
                Event::Results(generation, result) if generation == self.query_id => {
                    self.searching = false;
                    match result {
                        Ok(files) => self.files = files,
                        Err(_) => self
                            .message("File search unavailable. Open SearchWiz to check the index."),
                    }
                }
                _ => {}
            }
        }
        let fg = tasks::foreground();
        let fg = if self.shared && crate::native::shared_bar(fg) {
            host
        } else {
            fg
        };
        self.active = active_window(&self.tasks, self.active, fg, host);
        (self.clock, self.date, self.long_date) = crate::clock::text();
        if self.appearance.clock_12h {
            self.clock = twelve_hour(&self.clock);
        }
    }
}

fn active_window(tasks: &[Task], previous: isize, foreground: isize, host: isize) -> isize {
    // A taskbar click can activate ShellWiz before the button receives the
    // release. Only retain the previous highlight through that transition.
    let candidate = if foreground == host && host != 0 {
        previous
    } else {
        foreground
    };
    tasks
        .iter()
        .find(|t| t.id == candidate && !t.minimized)
        .map_or(0, |t| t.id)
}

fn twelve_hour(time: &str) -> String {
    let Some((hour, minutes)) = time.split_once(':') else {
        return time.into();
    };
    let Ok(hour) = hour.parse::<u32>() else {
        return time.into();
    };
    format!(
        "{}:{minutes} {}",
        (hour + 11) % 12 + 1,
        if hour < 12 { "AM" } else { "PM" }
    )
}

fn reorder<T>(list: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from == to || from >= list.len() || to >= list.len() {
        return false;
    }
    let item = list.remove(from);
    list.insert(to, item);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temporary_profile() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "ShellWiz-profile-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT_PREFS_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        root
    }

    fn test_entry(root: &Path, label: &str) -> Entry {
        Entry {
            label: label.into(),
            path: root.join(format!("{label}.exe")),
            kind: Kind::App,
        }
    }

    fn remove_preferences(path: &Path) {
        fs::remove_file(path).unwrap();
        fs::remove_file(path.with_extension("lock")).unwrap();
        fs::remove_dir(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn only_taskbar_focus_preserves_the_previous_active_window() {
        let mut tasks = [Task {
            id: 12,
            pid: 3,
            app: "Browser".into(),
            title: "My page".into(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: false,
        }];
        assert_eq!(active_window(&tasks, 0, 12, 8), 12);
        assert_eq!(active_window(&tasks, 12, 8, 8), 12);
        assert_eq!(active_window(&tasks, 12, 20, 8), 0);
        assert_eq!(active_window(&tasks, 12, 0, 8), 0);
        tasks[0].minimized = true;
        assert_eq!(active_window(&tasks, 12, 8, 8), 0);
    }

    #[test]
    fn settings_persist_across_two_writes_in_a_temporary_profile() {
        let root = temporary_profile();
        let path = root.join("desktop.json");
        let mut prefs: Preferences = serde_json::from_str(r#"{"pins":[]}"#).unwrap();
        prefs.store(&path).unwrap();
        prefs.theme = 2;
        prefs.appearance.left = true;
        prefs.appearance.search = SearchStyle::Icon;
        prefs.appearance.start_mark = StartMark::Spark;
        prefs.pins.push(StoredPin {
            label: "Example".into(),
            path: root.clone(),
            kind: "Folder".into(),
        });
        prefs.store(&path).unwrap();
        let persisted: Preferences = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        fs::remove_file(&path).unwrap();
        fs::remove_dir(&root).unwrap();
        assert_eq!(persisted.appearance, prefs.appearance);
        assert_eq!(persisted.theme, 2);
        assert_eq!(persisted.pins[0].path, root);
    }

    #[test]
    fn taskbar_edits_survive_independent_start_changes_and_reset() {
        let root = temporary_profile();
        let apps: Vec<_> = (0..8)
            .map(|n| test_entry(&root, &format!("App{n}")))
            .collect();
        let mut prefs = Preferences {
            pins: apps.iter().map(StoredPin::from).collect(),
            ..Default::default()
        };
        assert!(prefs.taskbar_entries().is_none());
        PinEdit::Taskbar(StoredPin::from(&apps[7]), true).apply(&mut prefs, &apps);
        assert_eq!(prefs.taskbar_entries().unwrap().len(), 7);
        PinEdit::Taskbar(StoredPin::from(&apps[0]), false).apply(&mut prefs, &apps);
        assert_eq!(prefs.entries(), apps);
        PinEdit::Remove(apps[7].path.clone()).apply(&mut prefs, &apps);
        let stored: Preferences =
            serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
        let bar = stored.taskbar_entries().unwrap();
        assert_eq!(bar.len(), 6);
        assert_eq!(bar.last(), Some(&apps[7]));
        assert!(!bar.contains(&apps[0]));
        PinEdit::Reset.apply(&mut prefs, &apps);
        assert!(prefs.taskbar_entries().is_none());
        fs::remove_dir(&root).unwrap();
    }

    #[test]
    fn simultaneous_taskbar_saves_merge_appearance_and_pins() {
        let root = temporary_profile();
        let path = root.join("desktop.json");
        let apps = [
            test_entry(&root, "Notepad"),
            test_entry(&root, "Paint"),
            test_entry(&root, "Clock"),
        ];
        let first = Preferences {
            pins: stored_defaults(&apps),
            ..Preferences::default()
        };
        first.store(&path).unwrap();
        let before = first.settings();
        let added = test_entry(&root, "SearchWiz");
        let left = PreferenceEdits {
            before,
            after: DesktopSettings {
                appearance: Appearance {
                    left: true,
                    ..before.appearance
                },
                ..before
            },
            pins: &[
                PinEdit::Remove(apps[2].path.clone()),
                PinEdit::Add(StoredPin::from(&added)),
            ],
            apps: &apps,
        };
        let right = PreferenceEdits {
            before,
            after: DesktopSettings {
                indexed: false,
                appearance: Appearance {
                    search: SearchStyle::Icon,
                    ..before.appearance
                },
                ..before
            },
            pins: &[PinEdit::Move {
                path: apps[1].path.clone(),
                anchor: apps[0].path.clone(),
                after: false,
            }],
            apps: &apps,
        };
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                barrier.wait();
                Preferences::update(&path, &left).unwrap();
            });
            barrier.wait();
            Preferences::update(&path, &right).unwrap();
        });
        let stored: Preferences =
            serde_json::from_slice(&Preferences::load(&path).unwrap().unwrap()).unwrap();
        remove_preferences(&path);
        assert!(stored.appearance.left);
        assert_eq!(stored.appearance.search, SearchStyle::Icon);
        assert_eq!(stored.indexed, Some(false));
        assert_eq!(stored.entries(), [apps[1].clone(), apps[0].clone(), added]);
    }

    #[test]
    fn a_first_save_keeps_empty_pins_written_after_startup() {
        let root = temporary_profile();
        let path = root.join("desktop.json");
        let before = Preferences::default().settings();
        assert!(Preferences::load(&path).unwrap().is_none());

        let established = Preferences {
            indexed: Some(false),
            appearance: Appearance {
                show_date: false,
                ..Appearance::default()
            },
            ..Preferences::default()
        };
        established.store(&path).unwrap();
        let edits = PreferenceEdits {
            before,
            after: DesktopSettings { theme: 2, ..before },
            pins: &[],
            apps: &[test_entry(&root, "Notepad")],
        };
        let (saved, bytes) = Preferences::update(&path, &edits).unwrap();
        assert_eq!(Preferences::load(&path).unwrap(), Some(bytes));
        remove_preferences(&path);
        assert!(saved.pins.is_empty());
        assert!(!saved.appearance.show_date);
        assert_eq!(saved.indexed, Some(false));
        assert_eq!(saved.theme, 2);
    }

    #[test]
    fn settings_round_trip_and_old_profiles_keep_default_layout() {
        let mut prefs: Preferences = serde_json::from_str(r#"{"pins":[],"theme":2}"#).unwrap();
        assert_eq!(prefs.appearance, Appearance::default());
        let old: Preferences =
            serde_json::from_str(r#"{"pins":[],"appearance":{"left":true}}"#).unwrap();
        assert!(old.appearance.left);
        assert_eq!(old.appearance.start_mark, StartMark::Tiles);
        prefs.appearance.left = true;
        prefs.appearance.search = SearchStyle::Hidden;
        prefs.appearance.desktop_clock = false;
        let encoded = serde_json::to_string(&prefs).unwrap();
        let other: Preferences = serde_json::from_str(&encoded).unwrap();
        assert_eq!(other.appearance, prefs.appearance);
        assert_eq!(other.theme, 2);
    }
    #[test]
    fn backdrop_receives_all_widget_combinations_together() {
        let more = cfg!(not(windows));
        for bits in 0..if more { 512 } else { 32 } {
            for theme in 0..3 {
                let sent = Appearance {
                    desktop_clock: bits & 1 != 0,
                    desktop_shortcuts: bits & 2 != 0,
                    storage: bits & 4 != 0,
                    clock_12h: bits & 8 != 0,
                    sunset_icons: bits & 16 != 0,
                    desktop_files: !more || bits & 32 != 0,
                    own_picture: !more || bits & 64 != 0,
                    desktop_system: !more || bits & 128 != 0,
                    desktop_calendar: more && bits & 256 != 0,
                    ..Default::default()
                };
                let mut target = Appearance::default();
                assert_eq!(
                    target.apply_wallpaper_message(sent.wallpaper_message(theme)),
                    theme
                );
                assert_eq!(target, sent);
            }
        }
    }
    #[test]
    fn am_pm_at_midnight_and_noon() {
        assert_eq!(twelve_hour("00:02"), "12:02 AM");
        assert_eq!(twelve_hour("12:09"), "12:09 PM");
        assert_eq!(twelve_hour("21:59"), "9:59 PM");
    }
    #[test]
    fn pin_moves_keep_target_indices_in_both_directions() {
        let mut list = vec![1, 2, 3];
        assert!(reorder(&mut list, 0, 2));
        assert_eq!(list, vec![2, 3, 1]);
        assert!(reorder(&mut list, 2, 0));
        assert!(!reorder(&mut list, 0, 3));
        assert_eq!(list, vec![1, 2, 3]);
    }
    #[test]
    fn default_order_is_independent_of_catalog_order() {
        let apps: Vec<_> = ["Notepad", "ZipWiz", "SearchWiz", "SpaceWiz", "Unused"]
            .into_iter()
            .map(|s| Entry {
                label: s.into(),
                path: s.into(),
                kind: Kind::App,
            })
            .collect();
        let pins = default_pins(&apps);
        assert_eq!(
            pins.iter().map(|e| e.label.as_str()).collect::<Vec<_>>(),
            ["SearchWiz", "SpaceWiz", "ZipWiz", "Notepad"]
        );
    }
}
