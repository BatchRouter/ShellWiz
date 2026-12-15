//! State shared by the desktop and panel. Window enumeration and indexed searches
//! never run in the event loop. Only the newest accepted search reaches the view.
use crate::{
    catalog::{self, Entry, Kind},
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
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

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
    pub show_date: bool,
    pub clock_12h: bool,
    pub desktop_clock: bool,
    pub desktop_shortcuts: bool,
    pub storage: bool,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            left: false,
            start_mark: StartMark::Tiles,
            search: SearchStyle::Box,
            show_pins: true,
            show_date: true,
            clock_12h: false,
            desktop_clock: true,
            desktop_shortcuts: true,
            storage: true,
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
    }
    pub fn apply_wallpaper_message(&mut self, value: usize) -> usize {
        self.desktop_clock = value & 4 != 0;
        self.desktop_shortcuts = value & 8 != 0;
        self.storage = value & 16 != 0;
        self.clock_12h = value & 32 != 0;
        (value & 3).min(2)
    }
}

pub struct View<'a> {
    pub appearance: Appearance,
    pub apps: &'a [Entry],
    pub places: &'a [Entry],
    pub pins: &'a [Entry],
    pub files: &'a [Entry],
    pub tasks: &'a [Task],
    pub active: isize,
    pub icons: &'a HashMap<isize, egui::TextureHandle>,
    pub app_icons: &'a HashMap<PathBuf, egui::TextureHandle>,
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
    Task(isize),
    MinimizeAll,
    Exit,
    Settings,
    Session,
    Quick,
    Shortcuts,
    Calendar,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Notifications,
    Closed,
    Windows,
    Start,
    Settings,
    Confirm,
    Quick,
    Shortcuts,
    Calendar,
}
#[derive(Serialize, Deserialize)]
struct StoredPin {
    label: String,
    path: PathBuf,
    kind: String,
}
#[derive(Serialize, Deserialize)]
struct Preferences {
    pins: Vec<StoredPin>,
    #[serde(default)]
    indexed: Option<bool>,
    #[serde(default)]
    theme: usize,
    #[serde(default)]
    appearance: Appearance,
}

impl Preferences {
    fn store(&self, path: &std::path::Path) -> std::io::Result<()> {
        use std::io::Write;
        let parent = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let bytes = serde_json::to_vec_pretty(self)?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut handle = fs::File::create_new(&tmp)?;
        let result = handle.write_all(&bytes).and_then(|_| handle.sync_data());
        drop(handle);
        let finish = result.and_then(|_| fs::rename(&tmp, path));
        if finish.is_err() {
            let _ = fs::remove_file(tmp);
        }
        finish
    }
}

fn config_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("ShellWiz").join("desktop.json"))
}
fn load_prefs() -> Option<Preferences> {
    serde_json::from_slice(&fs::read(config_path()?).ok()?).ok()
}

enum Event {
    Apps(Vec<Entry>, Vec<Entry>, bool),
    Tasks(Vec<Task>),
    Icon(PathBuf, egui::ColorImage),
    IconsLoaded,
    Results(u64, Result<Vec<Entry>, String>),
}
pub struct Model {
    pub settings: wiz_ui::settings::SettingsState,
    pub theme_error: Option<String>,
    pub apps: Vec<Entry>,
    pub places: Vec<Entry>,
    pub pins: Vec<Entry>,
    pub files: Vec<Entry>,
    pub tasks: Vec<Task>,
    pub active: isize,
    pub icons: HashMap<isize, egui::TextureHandle>,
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
    pub app_icons: HashMap<PathBuf, egui::TextureHandle>,
    event_rx: Receiver<Event>,
    query_tx: Sender<(u64, String)>,
    query_id: u64,
    latest: Arc<AtomicU64>,
    last_query: String,
    have_prefs: bool,
    persist: bool,
}
fn default_pins(apps: &[Entry]) -> Vec<Entry> {
    let mut pins = Vec::new();
    for label in [
        "SearchWiz",
        "SpaceWiz",
        "ZipWiz",
        "FileWiz",
        "KeyWiz",
        "CopyWiz",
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
    ] {
        if let Some(e) = apps.iter().find(|e| e.label.eq_ignore_ascii_case(label)) {
            pins.push(e.clone());
        }
    }
    // Places already has a permanent row. Keep manually pinned folders, but
    // don't duplicate it in the default grid for new profiles.
    pins.truncate(12);
    pins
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
                    let icon = if path.is_absolute() {
                        tasks::app_icon(&path)
                    } else {
                        crate::package_icon::load(&path)
                    };
                    if let Some(icon) = icon
                        && tx.send(Event::Icon(path, icon)).is_err()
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
        let prefs = (!verify).then(load_prefs).flatten();
        let have_prefs = prefs.is_some();
        let indexed = prefs.as_ref().and_then(|p| p.indexed).unwrap_or(true);
        let theme = prefs.as_ref().map_or(0, |p| p.theme.min(2));
        let appearance = prefs
            .as_ref()
            .map_or_else(Appearance::default, |p| p.appearance);
        let pins = prefs
            .into_iter()
            .flat_map(|p| p.pins)
            .filter_map(|p| {
                let kind = match p.kind.as_str() {
                    "App" => Kind::App,
                    "File" => Kind::File,
                    "Folder" => Kind::Folder,
                    _ => return None,
                };
                let entry = Entry {
                    label: if p.label == "Files" && p.path.ends_with("explorer.exe") {
                        "FileWiz".into()
                    } else {
                        p.label
                    },
                    path: p.path,
                    kind,
                };
                catalog::valid_path(&entry).then_some(entry)
            })
            .collect();
        let latest = Arc::new(AtomicU64::new(0));
        let capture = std::env::args().nth(1).as_deref() == Some("--render");
        let (event_rx, query_tx) =
            async_sources(ctx, session, wallpaper, verify, capture, latest.clone());
        Self {
            settings: wiz_ui::settings::SettingsState::on_page("themes"),
            theme_error: None,
            event_rx,
            query_tx,
            query_id: 0,
            latest,
            have_prefs,
            theme,
            appearance,
            loaded: false,
            icons_loaded: false,
            last_query: String::new(),
            apps: vec![],
            places: vec![],
            pins,
            files: vec![],
            tasks: vec![],
            active: 0,
            icons: HashMap::new(),
            searching: false,
            file_search: false,
            indexed,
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
            persist: !verify,
        }
    }
    pub fn view(&self) -> View<'_> {
        View {
            appearance: self.appearance,
            apps: &self.apps,
            places: &self.places,
            pins: &self.pins,
            files: &self.files,
            tasks: &self.tasks,
            active: self.active,
            icons: &self.icons,
            hotkey: &self.hotkey,
            app_icons: &self.app_icons,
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

    pub fn save(&mut self) {
        if !self.persist || !self.loaded {
            return;
        }
        let Some(path) = config_path() else { return };
        let config = Preferences {
            pins: self
                .pins
                .iter()
                .map(|p| StoredPin {
                    label: p.label.clone(),
                    path: p.path.clone(),
                    kind: format!("{:?}", p.kind),
                })
                .collect(),
            indexed: Some(self.indexed),
            theme: self.theme,
            appearance: self.appearance,
        };
        if config.store(&path).is_err() {
            self.message("Couldn’t save your desktop preferences.")
        }
    }
    pub fn reset_pins(&mut self) {
        self.pins = default_pins(&self.apps);
        self.save();
    }
    pub fn move_pin(&mut self, from: usize, to: usize) {
        if reorder(&mut self.pins, from, to) {
            self.save()
        }
    }
    pub fn pin(&mut self, entry: Entry) {
        if let Some(i) = self.pins.iter().position(|p| p.path == entry.path) {
            self.pins.remove(i);
        } else {
            self.pins.push(entry);
        }
        self.save();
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
                    if !self.have_prefs {
                        self.pins = default_pins(&apps)
                    }
                    self.apps = apps;
                    self.places = places;
                    self.loaded = true;
                }
                Event::IconsLoaded => self.icons_loaded = true,
                Event::Icon(path, image) => {
                    let label = format!("app-{}", self.app_icons.len());
                    self.app_icons.insert(
                        path,
                        ctx.load_texture(label, image, egui::TextureOptions::LINEAR),
                    );
                }
                Event::Tasks(mut fresh) => {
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
                            self.icons.entry(t.id).or_insert_with(|| {
                                ctx.load_texture(
                                    format!("app-{}", t.id),
                                    icon.clone(),
                                    egui::TextureOptions::LINEAR,
                                )
                            });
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
        self.active = active_window(&self.tasks, self.active, fg, host);
        (self.clock, self.date, self.long_date) = crate::native::clock();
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
    #[test]
    fn only_taskbar_focus_preserves_the_previous_active_window() {
        let mut tasks = [Task {
            id: 12,
            pid: 3,
            app: "Browser".into(),
            title: "My page".into(),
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
        let root = std::env::temp_dir().join(format!(
            "ShellWiz-profile-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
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
        for bits in 0..16 {
            for theme in 0..3 {
                let sent = Appearance {
                    desktop_clock: bits & 1 != 0,
                    desktop_shortcuts: bits & 2 != 0,
                    storage: bits & 4 != 0,
                    clock_12h: bits & 8 != 0,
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
