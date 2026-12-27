//! What happens when something is chosen, by pointer or by keys.
use super::*;
use crate::model::Brightness;

impl App {
    pub(crate) fn action(&mut self, action: Action, ctx: &egui::Context) {
        self.action_serial = self.action_serial.wrapping_add(1);
        let menu_was_open = self.model.panel != Panel::Closed;
        match action {
            Action::Notifications if cfg!(windows) && self.model.shared => {
                self.panel(Panel::Closed);
                self.current.notices();
            }
            Action::Notifications => self.toggle_panel(Panel::Notifications),
            Action::WindowsTray => {
                self.panel(Panel::Closed);
                self.current.show_tray();
            }
            Action::Multitasking => {
                self.panel(Panel::Closed);
                if let Err(e) = current::multitasking() {
                    self.model.message(e);
                    self.panel(Panel::Start);
                }
            }
            Action::KeyWiz => {
                self.panel(Panel::Closed);
                if let Err(e) =
                    env::current_exe().and_then(|p| Command::new(p.with_file_name(KEYWIZ)).spawn())
                {
                    self.model.message(format!("Couldn’t open KeyWiz. {e}"));
                    self.panel(Panel::Start);
                }
            }
            #[cfg(windows)]
            Action::SnapLayouts => self.snap_window(snap::Command::Picker),
            #[cfg(not(windows))]
            Action::SnapLayouts => match self.snap.target() {
                Ok(_) => self.toggle_panel(Panel::Snap),
                Err(message) => {
                    self.model.message(message);
                    self.panel(Panel::Start);
                }
            },
            Action::Snap(command) => self.snap_window(command),
            #[cfg(not(windows))]
            Action::Power(power) => {
                self.panel(Panel::Closed);
                self.work(ctx, move || session::power(power).map(|()| None));
            }
            #[cfg(not(windows))]
            Action::PowerMenu => {
                crate::power_menu::open(ctx);
                self.panel(Panel::Start);
            }
            #[cfg(target_os = "linux")]
            Action::Deed(deed) => {
                if matches!(deed, crate::deeds::Deed::Shot(_)) {
                    // Otherwise the menu it was chosen in is in the picture.
                    self.panel(Panel::Closed);
                }
                crate::deeds::ask(deed);
            }
            Action::Taskbar => self.enter_taskbar(ctx),
            #[cfg(target_os = "linux")]
            Action::DesktopKeys => self.call_desktop(ctx),
            Action::Quick => self.toggle_panel(Panel::Quick),
            Action::Network => self.toggle_panel(Panel::Network),
            Action::Mixer => self.toggle_panel(Panel::Mixer),
            Action::TrayApps => self.toggle_panel(Panel::TrayApps),
            Action::Shortcuts => self.toggle_panel(Panel::Shortcuts),
            Action::Calendar => self.toggle_panel(Panel::Calendar),
            // Only the first taskbar listens, so it has the list.
            #[cfg(target_os = "linux")]
            Action::Clipboard if self.mode == Mode::Secondary => {
                self.panel(Panel::Closed);
                let ask = ["--do".to_owned(), "clipboard".to_owned()];
                // The answer can take a moment, so do not wait while drawing.
                std::thread::spawn(move || {
                    if let Err(error) = current::remote(&ask) {
                        crate::log(&error);
                    }
                });
            }
            Action::Clipboard => {
                crate::clips::opened();
                self.toggle_panel(Panel::Clipboard);
            }
            // Only the first taskbar has the keys.
            #[cfg(target_os = "linux")]
            Action::ScreenKeys if self.mode == Mode::Secondary => {
                self.panel(Panel::Closed);
                let ask = ["--do".to_owned(), "on-screen-keyboard".to_owned()];
                std::thread::spawn(move || {
                    if let Err(error) = current::remote(&ask) {
                        crate::log(&error);
                    }
                });
            }
            #[cfg(target_os = "linux")]
            Action::ScreenKeys => {
                self.panel(Panel::Closed);
                self.toggle_screen_keys();
            }
            #[cfg(windows)]
            Action::ScreenKeys => {
                self.panel(Panel::Closed);
                if let Err(sentence) = crate::screen_keys::open_of_windows() {
                    self.model.message(sentence);
                    self.panel(Panel::Notifications);
                }
            }
            #[cfg(not(any(windows, target_os = "linux")))]
            Action::ScreenKeys => {
                self.model
                    .message("There is no on-screen keyboard here on a Mac.".into());
                self.panel(Panel::Start);
            }
            #[cfg(target_os = "linux")]
            Action::Emoji => {
                crate::emoji::opened();
                self.toggle_panel(Panel::Emoji);
            }
            #[cfg(not(target_os = "linux"))]
            Action::Emoji => {
                self.model.message(if cfg!(windows) {
                    "Press the Windows key and the period key for emoji and symbols."
                } else {
                    "Press Control, Command and Space for emoji and symbols."
                });
                self.panel(Panel::Start);
            }
            #[cfg(target_os = "linux")]
            Action::Signs => self.toggle_panel(Panel::Signs),
            Action::Toggle => self.toggle_panel(Panel::Start),
            Action::TaskMenu(key, center_x, target) => {
                self.app_menu = Some(surfaces::AppMenu::new(key, center_x, target));
                self.panel(Panel::TaskMenu);
            }
            Action::WindowOp(op, id, pid) => {
                if self.model.panel != Panel::Previews || op != tasks::ops::Op::Close {
                    self.panel(Panel::Closed);
                }
                if let Err(error) = self.window_op(op, id, pid) {
                    self.model.message(error);
                    self.panel(Panel::Notifications);
                }
            }
            Action::CloseGroup(windows) => {
                self.panel(Panel::Closed);
                let failed = windows
                    .into_iter()
                    .filter(|(id, pid)| self.window_op(tasks::ops::Op::Close, *id, *pid).is_err())
                    .count();
                if failed != 0 {
                    self.model.message(format!(
                        "Couldn’t request a normal close for {failed} windows."
                    ));
                    self.panel(Panel::Notifications);
                }
            }
            Action::WindowGroup(key, center_x) => {
                if self.window_picker.as_ref().is_some_and(|p| p.key() == key) {
                    self.panel(Panel::Closed);
                } else {
                    self.window_picker = Some(surfaces::WindowPicker::new(key, center_x));
                    self.panel(Panel::Windows);
                }
            }
            Action::Dismiss => self.panel(Panel::Closed),
            Action::Mute => self.tray.toggle_mute(ctx),
            Action::Files => {
                let app = ["FileWiz", "File Explorer"]
                    .iter()
                    .find_map(|name| self.model.apps.iter().find(|e| e.label == *name));
                let files = app.cloned().map(Action::Launch);
                self.open_or_explain(files.or_else(desktop::home_folder), ctx);
            }
            Action::TaskManager => {
                let app = catalog::task_manager(&self.model.apps);
                self.open_or_explain(app.cloned().map(Action::Launch), ctx);
            }
            Action::Settings => self.open_settings(ctx, None),
            Action::SettingsPage(id) => self.open_settings(ctx, Some(id)),
            Action::SettingsOption(id, place) => {
                crate::mark::set(ctx, place);
                self.open_settings(ctx, Some(id));
            }
            Action::Exit => {
                if !self
                    .bars
                    .as_ref()
                    .is_some_and(|bars| bars.forward(bars::EXIT))
                {
                    #[cfg(target_os = "linux")]
                    if session::own() && !session::ending() {
                        self.panel(Panel::Closed);
                        session::sign_out();
                        return;
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Action::Pin(entry) if self.model.panel == Panel::TaskMenu => {
                self.model.pin_taskbar(entry);
                self.panel(Panel::Closed);
            }
            Action::Pin(entry) => self.model.pin(entry),
            Action::MovePin(from, to) => match surfaces::drag::on_bar(from) {
                Some(from) => self.move_bar_pin(from, to),
                None => self.model.move_pin(from, to),
            },
            Action::Session => {
                if self.mode.session() {
                    return;
                }
                if self.model.panel != Panel::Confirm {
                    self.panel(Panel::Confirm);
                    return;
                }
                self.panel(Panel::Closed);
                let result =
                    env::current_exe().and_then(|path| Command::new(path).arg("--session").spawn());
                if let Err(e) = result {
                    self.model.message(format!("Couldn’t open desktop: {e}"));
                    self.panel(Panel::Start)
                }
            }
            #[cfg(target_os = "linux")]
            Action::Launch(entry) if catalog::own_page(&entry.path).is_some() => {
                self.open_settings(ctx, catalog::own_page(&entry.path));
            }
            Action::Launch(entry) => {
                self.panel(Panel::Closed);
                self.work(ctx, move || open_entry(&entry));
            }
            #[cfg(target_os = "linux")]
            Action::OpenWith(entry, files) => {
                self.panel(Panel::Closed);
                // Here the sentence must be seen: the bar has no focus after a
                // drop, so a background launch would only keep it in the list.
                if let Err(message) = catalog::open_files(&entry, &files) {
                    self.model.message(message);
                    self.panel(Panel::Notifications);
                }
            }
            #[cfg(target_os = "linux")]
            Action::AppTask(entry, task) => {
                self.panel(Panel::Closed);
                if let Err(message) = catalog::run_task(&entry, &task) {
                    self.model.message(message);
                    self.panel(Panel::Notifications);
                }
            }
            #[cfg(target_os = "linux")]
            Action::Uninstall(entry) => {
                self.settings.ask_to_remove(entry.path);
                self.open_settings(ctx, Some("apps"));
            }
            #[cfg(windows)]
            Action::Uninstall(entry) => {
                self.panel(Panel::Closed);
                if !crate::machine::open_page("appsfeatures") {
                    let label = &entry.label;
                    self.model.message(format!(
                        "Windows could not open its list of apps to remove {label}."
                    ));
                }
            }
            #[cfg(windows)]
            Action::OpenAsAdmin(entry) => {
                self.panel(Panel::Closed);
                self.work(ctx, move || catalog::launch_as_admin(&entry).map(|()| None));
            }
            Action::Copy(text) => {
                self.panel(Panel::Closed);
                ctx.copy_text(text);
            }
            Action::Light(light) => {
                self.panel(Panel::Closed);
                self.model.appearance.brightness = if light {
                    Brightness::Light
                } else {
                    Brightness::Dark
                };
                self.model.follow_brightness(ctx);
            }
            Action::Task(id) => {
                self.panel(Panel::Closed);
                let result = self
                    .model
                    .tasks
                    .iter()
                    .find(|task| task.id == id)
                    .ok_or_else(|| "The window is no longer available.".to_owned())
                    .and_then(|task| {
                        tasks::switch_to(task, self.model.active == id && !menu_was_open)
                    });
                if let Err(e) = result {
                    self.model.message(e);
                    self.panel(Panel::Start)
                }
            }
            Action::TileAll => {
                self.panel(Panel::Closed);
                let open = self.model.tasks.iter().filter(|task| !task.minimized);
                let open: Vec<_> = open.map(|task| (task.id, task.pid)).collect();
                match tile::Tiled::all(&self.snap, &open) {
                    // The first places stay known when it is done twice.
                    Ok(new) => drop(self.tiled.get_or_insert(new)),
                    Err(message) => self.model.message(message),
                }
            }
            Action::Windows(wish) => {
                if !self.settings.open {
                    self.panel(Panel::Closed);
                }
                self.windows_wish(ctx, wish);
            }
            #[cfg(target_os = "linux")]
            Action::Overview => self.show_overview(ctx),
            Action::TileUndo => {
                self.panel(Panel::Closed);
                if let Some(tiled) = self.tiled.take() {
                    tiled.undo(&self.snap);
                }
            }
            Action::MinimizeAll => {
                self.panel(Panel::Closed);
                if self
                    .bars
                    .as_ref()
                    .is_some_and(|bars| bars.forward(bars::SHOW_DESKTOP))
                {
                    return;
                }
                if let Err(message) = self
                    .show_desktop
                    .toggle(&self.model.tasks, self.model.active)
                {
                    self.model.message(message);
                }
            }
        }
        ctx.request_repaint();
    }

    fn move_bar_pin(&mut self, from: usize, to: usize) {
        let entries = surfaces::drag::repins(&self.model.view(), from, to);
        for entry in entries {
            // Off and on again puts it at the end, and the model saves both.
            self.model.pin_taskbar(entry.clone());
            self.model.pin_taskbar(entry);
        }
    }

    pub(super) fn snap_window(&mut self, command: snap::Command) {
        self.panel(Panel::Closed);
        match self.snap.command(command) {
            // Windows offers the other windows itself.
            #[cfg(target_os = "linux")]
            Ok(()) => {
                if let Ok(id) = self.snap.target() {
                    self.offer_beside(id, command);
                }
            }
            #[cfg(not(target_os = "linux"))]
            Ok(()) => {}
            Err(e) => {
                self.model.message(e);
                self.panel(Panel::Start);
            }
        }
    }

    fn open_or_explain(&mut self, app: Option<Action>, ctx: &egui::Context) {
        if let Some(app) = app {
            self.action(app, ctx);
        } else {
            self.model.message("The app isn’t available in Start yet.");
            self.panel(Panel::Start);
        }
    }

    pub(super) fn shortcut(&mut self, key: shellwiz::keywiz::Action, ctx: &egui::Context) {
        if let Some(command) = crate::commands::of_key(key) {
            self.action(command.action.clone(), ctx);
        }
    }
}
