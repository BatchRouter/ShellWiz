//! Where the state comes from: the first apps, windows and searches, and each new one.
use super::*;
pub(super) enum Event {
    Apps(Vec<Entry>, Vec<Entry>, bool),
    Tasks(Vec<Task>),
    AppArtwork(PathBuf, Option<&'static str>, Option<egui::ColorImage>),
    IconsLoaded,
    Results(u64, Result<Vec<Entry>, String>),
}

pub(super) fn default_pins(apps: &[Entry]) -> Vec<Entry> {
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

pub(super) fn stored_defaults(apps: &[Entry]) -> Vec<StoredPin> {
    default_pins(apps).iter().map(StoredPin::from).collect()
}

fn async_sources(
    ctx: &egui::Context,
    session: bool,
    wallpaper: bool,
    verify: bool,
    capture: bool,
    pinned: Vec<PathBuf>,
    latest: Arc<AtomicU64>,
) -> (Receiver<Event>, Sender<(u64, String)>) {
    let (tx, rx) = mpsc::channel();
    let (qtx, qrx) = mpsc::channel::<(u64, String)>();
    if !wallpaper && !capture {
        let tx = tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut changes = tasks::Changes::new();
            loop {
                let tasks = tasks::scan();
                if tx.send(Event::Tasks(tasks)).is_err() {
                    break;
                }
                ctx.request_repaint();
                changes.wait(session);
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
            let mut paths: Vec<_> = apps
                .iter()
                .filter(|e| e.label != "FileWiz")
                .map(|e| e.path.clone())
                .collect();
            let pinned = if pinned.is_empty() {
                default_pins(&apps).into_iter().map(|e| e.path).collect()
            } else {
                pinned
            };
            // These are not in the list of apps, and a pin still needs its icon.
            #[cfg(target_os = "linux")]
            paths.extend(
                pinned
                    .iter()
                    .filter(|path| catalog::own_page(path).is_some())
                    .cloned(),
            );
            pinned_first(&mut paths, &pinned);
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
                    if i < pinned.len() || i % 20 == 0 {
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
        #[cfg(target_os = "linux")]
        let mut rules = crate::learned::rules::shown();
        #[cfg(target_os = "linux")]
        let mut lists = 0;
        while let Ok((mut generation, mut text)) = qrx.recv() {
            // Only the newest question is asked. No pause for more typing: the
            // answer should be there while the key is still in mind.
            while let Ok((g, q)) = qrx.try_recv() {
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
            #[cfg(target_os = "linux")]
            {
                if catalog::lists_made() != lists {
                    lists = catalog::lists_made();
                    cache.clear();
                }
                let now = crate::learned::rules::read();
                if now != rules {
                    cache.clear();
                    rules = now;
                }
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
                #[cfg(target_os = "linux")]
                let result = catalog::search_files_outside(&text, &rules.left_out, obsolete);
                #[cfg(not(target_os = "linux"))]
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
        let folders = Arc::new(prefs.shown_folders());
        let (pins, taskbar_pins) = (prefs.entries(), prefs.taskbar_entries());
        let pinned = taskbar_pins
            .iter()
            .flatten()
            .chain(&pins)
            .map(|entry| entry.path.clone())
            .collect();
        let (event_rx, query_tx) = async_sources(
            ctx,
            session,
            wallpaper,
            verify,
            capture,
            pinned,
            latest.clone(),
        );
        Self {
            settings: wiz_ui::settings::SettingsState::on_page("themes"),
            shell_mode: Default::default(),
            signin: None,
            theme_error: None,
            #[cfg(windows)]
            window_style: if verify || session {
                Default::default()
            } else {
                crate::pages::window_style::Settings::load()
            },
            event_rx,
            query_tx,
            query_id: 0,
            latest,
            prefs_bytes,
            saved_settings,
            prefs_file: None,
            prefs_due: true,
            pin_edits: Vec::new(),
            save_when_loaded: false,
            theme: saved_settings.theme,
            appearance: saved_settings.appearance,
            loaded: false,
            icons_loaded: false,
            last_query: String::new(),
            lists_made: 0,
            apps: vec![],
            places: vec![],
            pins,
            folders,
            taskbar_pins,
            files: vec![],
            tasks: vec![],
            tasks_known: false,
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

    pub fn poll(&mut self, ctx: &egui::Context, host: isize) {
        self.refresh_preferences(ctx);
        for edit in folders::asked(ctx) {
            self.edit_folder(edit);
        }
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
                    self.tasks_known = true;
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
        folders::publish(ctx, self.folders.clone());
        self.active = active_window(&self.tasks, self.active, fg, host);
        (self.clock, self.date, self.long_date) = crate::clock::text();
        if self.appearance.clock_12h {
            self.clock = crate::clock::twelve_hour(&self.clock);
        }
    }
}

/// The icons on the taskbar are seen at once, the others only in Start.
pub(super) fn pinned_first(paths: &mut [PathBuf], pinned: &[PathBuf]) {
    paths.sort_by_key(|path| {
        pinned
            .iter()
            .position(|pin| pin == path)
            .unwrap_or(usize::MAX)
    });
}

pub(super) fn active_window(
    tasks: &[Task],
    previous: isize,
    foreground: isize,
    host: isize,
) -> isize {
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
