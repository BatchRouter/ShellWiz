//! What happens when something is chosen, by pointer or by keys.
use super::*;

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
            #[cfg(not(windows))]
            Action::Snap(command) => self.snap_window(command),
            #[cfg(not(windows))]
            Action::Power(power) => {
                self.panel(Panel::Closed);
                self.work(ctx, move || session::power(power).map(|()| None));
            }
            Action::Quick => self.toggle_panel(Panel::Quick),
            Action::Network => self.toggle_panel(Panel::Network),
            Action::Mixer => self.toggle_panel(Panel::Mixer),
            Action::TrayApps => self.toggle_panel(Panel::TrayApps),
            Action::Shortcuts => self.toggle_panel(Panel::Shortcuts),
            Action::Calendar => self.toggle_panel(Panel::Calendar),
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
            Action::Settings => self.open_settings(ctx, None),
            Action::SettingsPage(id) => self.open_settings(ctx, Some(id)),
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
            Action::MovePin(from, to) => self.model.move_pin(from, to),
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
            Action::Launch(entry) => {
                self.panel(Panel::Closed);
                self.work(ctx, move || open_entry(&entry));
            }
            Action::Copy(text) => {
                self.panel(Panel::Closed);
                ctx.copy_text(text);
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

    pub(super) fn snap_window(&mut self, command: snap::Command) {
        self.panel(Panel::Closed);
        if let Err(e) = self.snap.command(command) {
            self.model.message(e);
            self.panel(Panel::Start);
        }
    }

    pub(super) fn shortcut(&mut self, key: shellwiz::keywiz::Action, ctx: &egui::Context) {
        use shellwiz::keywiz::Action as Key;
        match key {
            Key::Start => self.action(Action::Toggle, ctx),
            Key::FileWiz | Key::TaskManager => {
                let item = if key == Key::TaskManager {
                    catalog::task_manager(&self.model.apps)
                } else {
                    ["FileWiz", "File Explorer"]
                        .iter()
                        .find_map(|name| self.model.apps.iter().find(|e| e.label == *name))
                }
                .cloned();
                if let Some(item) = item {
                    self.action(Action::Launch(item), ctx)
                } else if let Some(home) = desktop::home_folder().filter(|_| key == Key::FileWiz) {
                    self.action(home, ctx)
                } else {
                    self.model.message("The app isn’t available in Start yet.");
                    self.panel(Panel::Start);
                }
            }
            Key::ShowDesktop => self.action(Action::MinimizeAll, ctx),
            Key::Settings => self.action(Action::Settings, ctx),
            Key::Notifications => self.action(Action::Notifications, ctx),
            Key::KeyWiz => self.action(Action::KeyWiz, ctx),
            Key::SnapLayouts => self.action(Action::SnapLayouts, ctx),
            Key::SnapLeft => self.snap_window(snap::Command::Left),
            Key::SnapRight => self.snap_window(snap::Command::Right),
            Key::Maximize => self.snap_window(snap::Command::Maximize),
            Key::Restore => self.snap_window(snap::Command::Restore),
        }
    }
}
