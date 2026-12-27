//! What a person or a panel can change in the state.
use super::*;

impl Model {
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
        // A theme replaces a color of one's own.
        self.appearance.accent_from_picture = false;
        let look = wiz_ui::theme::look(ctx);
        if look.accent.is_some() {
            let accent = None;
            self.choose_look(ctx, wiz_ui::Look { accent, ..look });
        }
    }

    /// Dark or light, the contrast and the accent, for all apps.
    pub fn choose_look(&mut self, ctx: &egui::Context, look: wiz_ui::Look) {
        if self.persist
            && let Err(error) = wiz_ui::theme::write_look(look)
        {
            self.theme_error = Some(format!("Couldn’t save colors. {error}"));
            return;
        }
        self.theme_error = None;
        wiz_ui::theme::apply_look(ctx, wiz_ui::Product::ShellWiz, look);
    }

    /// Any color as the accent. Apps that only know themes get the closest one.
    pub fn choose_accent(&mut self, ctx: &egui::Context, accent: egui::Color32) {
        self.choose_colors(ctx, Some(wiz_ui::palette::nearest(accent)));
        if self.theme_error.is_none() {
            let accent = Some(accent);
            let look = wiz_ui::theme::look(ctx);
            self.choose_look(ctx, wiz_ui::Look { accent, ..look });
        }
    }

    /// Uses what the options about colors say now.
    pub fn follow_brightness(&mut self, ctx: &egui::Context) {
        let before = wiz_ui::theme::look(ctx);
        let look = crate::looks::wanted(&self.appearance, before);
        if look != before {
            self.choose_look(ctx, look);
        }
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

    pub(super) fn desktop_settings(&self) -> DesktopSettings {
        DesktopSettings {
            indexed: self.indexed,
            theme: self.theme,
            appearance: self.appearance,
        }
    }

    pub(super) fn apply_settings(&mut self, settings: DesktopSettings) {
        self.indexed = settings.indexed;
        self.theme = settings.theme;
        self.appearance = settings.appearance;
        if !self.indexed {
            self.query("");
        }
    }

    pub(super) fn refresh_preferences(&mut self, ctx: &egui::Context) {
        if !self.persist || !(self.shared || self.session) {
            return;
        }
        let Some(path) = config_path() else { return };
        // Another window or program can change them.
        let watch = || {
            let paths = vec![path.clone()];
            #[cfg(windows)]
            let paths = if self.session {
                paths
            } else {
                let mut paths = paths;
                paths.push(path.with_file_name(crate::pages::window_style::Settings::FILE));
                paths
            };
            wiz_ui::watch::Files::new(ctx, paths)
        };
        self.prefs_due |= self.prefs_file.get_or_insert_with(watch).changed();
        if !self.prefs_due {
            return;
        }
        #[cfg(windows)]
        if !self.session {
            self.window_style = crate::pages::window_style::Settings::load();
        }
        self.prefs_due = false;
        let Some(bytes) = Preferences::load(&path).ok().flatten() else {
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
        self.folders = Arc::new(prefs.shown_folders());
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
                self.folders = Arc::new(prefs.shown_folders());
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
        self.folders = Default::default();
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
            folders::normalize(Arc::make_mut(&mut self.folders), &self.pins);
            PinEdit::Remove(entry.path)
        } else {
            let pin = StoredPin::from(&entry);
            self.pins.push(entry);
            PinEdit::Add(pin)
        };
        self.save_pin_edit(edit);
    }

    pub fn edit_folder(&mut self, edit: FolderEdit) {
        let edit = PinEdit::Folder(edit);
        // Shown at once, also where nothing is saved.
        let mut now = Preferences {
            pins: self.pins.iter().map(StoredPin::from).collect(),
            folders: self.folders.to_vec(),
            ..Preferences::default()
        };
        edit.apply(&mut now, &self.apps);
        self.pins = now.entries();
        self.folders = Arc::new(now.shown_folders());
        self.save_pin_edit(edit);
    }

    pub fn query(&mut self, text: &str) {
        let s = text.trim();
        let target = if self.file_search && self.indexed && s.chars().count() >= 2 {
            s
        } else {
            ""
        };
        // A new index can answer what was just asked with more.
        #[cfg(target_os = "linux")]
        let lists = catalog::lists_made();
        #[cfg(not(target_os = "linux"))]
        let lists = 0;
        if target == self.last_query && lists == self.lists_made {
            return;
        }
        self.lists_made = lists;
        self.query_id += 1;
        self.latest.store(self.query_id, Ordering::Release);
        self.last_query = target.into();
        self.files.clear();
        self.searching = !target.is_empty();
        let _ = self.query_tx.send((self.query_id, target.into()));
    }
}

pub(super) fn reorder<T>(list: &mut Vec<T>, from: usize, to: usize) -> bool {
    if from == to || from >= list.len() || to >= list.len() {
        return false;
    }
    let item = list.remove(from);
    list.insert(to, item);
    true
}

#[cfg(windows)]
impl Model {
    pub(crate) fn window_style_controls(&mut self, ui: &mut egui::Ui) {
        use crate::pages::window_style;
        if self.session {
            ui.weak("Window styling is available when ShellWiz runs on your Windows desktop.");
        } else {
            window_style::controls(ui, &mut self.window_style, self.persist);
        }
    }
}
