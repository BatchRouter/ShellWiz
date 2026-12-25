//! Opt-in local checks. The session probe runs on a unique non-input
//! desktop and only controls the disposable process it launched itself.
use crate::{App, Mode, Panel, log, native, tasks};
use eframe::egui::{self, Rect};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub struct Probe {
    step: usize,
    at: Instant,
    screenshot: bool,
    target: Option<Child>,
    task_id: isize,
}
impl Probe {
    pub fn launched(&mut self, child: Child) {
        self.target = Some(child);
    }
    fn stop_fixture(&mut self) {
        // The probe controls only disposable children it launched itself.
        // Never look up or terminate a process by window title or by PID.
        if let Some(child) = self.target.as_mut()
            && matches!(child.try_wait(), Ok(None))
            && child.kill().is_ok()
        {
            let _ = child.wait();
        }
    }
    fn abort(&mut self, message: &str) -> ! {
        self.stop_fixture();
        fail(message)
    }
    pub fn reset_clock(&mut self) {
        self.at = Instant::now();
    }
    pub fn new() -> Self {
        Self {
            step: 0,
            at: Instant::now(),
            screenshot: false,
            target: None,
            task_id: 0,
        }
    }
    fn next(&mut self) {
        self.step += 1;
        self.at = Instant::now();
        self.screenshot = false
    }
    fn owned(&self) -> bool {
        self.target
            .as_ref()
            .is_some_and(|p| native::alive(self.task_id, p.id()))
    }
    fn capture(&mut self, ctx: &egui::Context, label: &str) -> bool {
        if !self.screenshot {
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            self.screenshot = true;
            return false;
        }
        let image = ctx.input(|i| {
            i.events.iter().find_map(|e| {
                if let egui::Event::Screenshot { image, .. } = e {
                    Some(image.clone())
                } else {
                    None
                }
            })
        });
        if let Some(image) = image {
            let prefix = if crate::has("--left") {
                "left-"
            } else if crate::has("--compact") {
                "compact-"
            } else {
                ""
            };
            if label == "desktop" {
                let height = ((crate::bar_h() * ctx.pixels_per_point()).round() as usize)
                    .min(image.height());
                let bar =
                    image.region_by_pixels([0, image.height() - height], [image.width(), height]);
                let path = format!("evidence/{prefix}taskbar.png");
                if let Err(e) = shellwiz::save_screenshot(&path, &bar) {
                    fail(&format!("Saving taskbar: {e}"))
                }
            }
            let path = format!("evidence/{prefix}{label}.png");
            if let Err(e) = shellwiz::save_screenshot(&path, &image) {
                fail(&format!("Saving preview: {e}"))
            }
            log(&format!(
                "Captured {path} ({}x{})",
                image.width(),
                image.height()
            ));
            self.next();
            return true;
        }
        false
    }
}
fn fail(message: &str) -> ! {
    log(&format!("Verification failed: {message}"));
    std::process::exit(3)
}
impl App {
    pub(super) fn demo(&mut self, ctx: &egui::Context) {
        let t = self.check.at.elapsed().as_millis();
        match self.check.step {
            0 if t > 700 => {
                self.panel(Panel::Start);
                self.check.step = 1;
            }
            1 if t > 2500 => {
                self.ui.query = "SpaceWiz".into();
                self.check.step = 2;
            }
            2 if t > 4700 => {
                self.panel(Panel::Closed);
                let path = std::env::current_dir().unwrap().join("src");
                self.check.target = crate::launch_files(&path).ok().flatten();
                self.check.step = 3;
            }
            3 if t > 5900 => {
                if let Some(target) = &self.check.target
                    && let Some(task) = self
                        .model
                        .tasks
                        .iter()
                        .find(|task| native::alive(task.id, target.id()))
                {
                    self.check.task_id = task.id;
                    let focused = tasks::foreground() == task.id;
                    log(&format!(
                        "Timed test: FileWiz task detected, foreground {focused}"
                    ));
                    if !focused {
                        let _ = tasks::activate(task.id);
                    }
                    self.check.step = 4;
                }
            }
            4 if t > 6650 && self.check.owned() => {
                log(&format!(
                    "Timed test: active FileWiz window {}",
                    tasks::foreground() == self.check.task_id
                ));
                let _ = tasks::minimize(self.check.task_id);
                self.check.step = 5;
            }
            5 if t > 7150 && self.check.owned() => {
                let mini = unsafe { IsIconic(self.check.task_id as HWND) } != 0;
                let _ = tasks::activate(self.check.task_id);
                log(&format!("Timed test: minimize {mini}, requested restore"));
                self.check.step = 6;
            }
            6 if t > 7800 && self.check.owned() => {
                let restored = unsafe { IsIconic(self.check.task_id as HWND) } == 0;
                let focused = tasks::foreground() == self.check.task_id;
                log(&format!(
                    "Timed test: restored {restored}, foreground {focused}"
                ));
                unsafe {
                    PostMessageW(self.check.task_id as HWND, WM_CLOSE, 0, 0);
                }
                self.check.step = 7;
            }
            _ => {}
        }
        ctx.request_repaint_after(Duration::from_millis(60));
    }
    pub(super) fn probe_attach(&mut self, ctx: &egui::Context, bar: Rect, popup: Rect) {
        if self.started.elapsed() > Duration::from_secs(28) {
            fail("Shared desktop verification timed out")
        }
        let Some(id) = std::env::args()
            .nth(2)
            .and_then(|v| v.parse::<isize>().ok())
        else {
            fail("Missing shared fixture HWND")
        };
        let Some(pid) = std::env::args().nth(3).and_then(|v| v.parse::<u32>().ok()) else {
            fail("Missing shared fixture PID")
        };
        let Some(extra_pid) = std::env::args()
            .nth(4)
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|v| *v != pid)
        else {
            fail("Missing distinct secondary fixture PID")
        };
        let other = self
            .model
            .tasks
            .iter()
            .find(|t| t.pid == extra_pid && t.app == "FileWiz" && native::alive(t.id, t.pid))
            .map(|t| t.id);
        if !self.model.loaded || self.check.at.elapsed() < Duration::from_millis(320) {
            return;
        }
        if !self.model.shared || self.host.reserved || !native::alive(id, pid) {
            fail("Shared host changed the fixture or reserved another taskbar")
        }
        if !self
            .model
            .tasks
            .iter()
            .any(|task| task.id == id && task.app == "FileWiz")
        {
            return;
        }
        let px = ctx.pixels_per_point();
        let hit =
            |p: egui::Pos2| native::hit(self.host.handle, (p.x * px) as i32, (p.y * px) as i32);
        match self.check.step {
            0 if hit(bar.center()) && !hit(popup.center()) => {
                // Exercise setup and shutdown on the disposable desktop only.
                // SendInput would target the user's real desktop, so check the
                // panel transitions via the listener's message below instead.
                crate::session::ensure_probe_desktop().unwrap_or_else(|e| fail(&e));
                let guard = self.host.install_win_key().unwrap_or_else(|e| fail(&e));
                drop(guard);
                log("PASS installed and removed the Win tap listener on the isolated desktop.");
                self.panel(Panel::Shortcuts)
            }
            1 if hit(bar.center()) && hit(popup.center()) => {
                self.action(crate::Action::WindowsTray, ctx)
            }
            2 if !hit(bar.center()) && !hit(popup.center()) => {
                if !crate::win_key::post_start(self.host.handle) {
                    fail("Failed to post the Win tap to the shared taskbar");
                }
            }
            3 if self.model.panel == Panel::Start && hit(bar.center()) && hit(popup.center()) => {
                if !crate::win_key::post_start(self.host.handle) {
                    fail("Failed to post the second Win tap");
                }
            }
            4 if self.model.panel == Panel::Closed && hit(bar.center()) && !hit(popup.center()) => {
                log("PASS Win tap messages restored the shared bar, opened Start and closed it.");
                // Operate exclusively on the disposable fixture, even if an
                // unexpected process opens a window on the test desktop.
                self.model.tasks.retain(|t| t.pid == pid && t.id == id);
                if self.model.tasks.len() != 1 || unsafe { IsIconic(id as HWND) } != 0 {
                    fail("Missing normal FileWiz fixture before Show desktop");
                }
                self.action(crate::Action::MinimizeAll, ctx);
            }
            5 if unsafe { IsIconic(id as HWND) } != 0 && !self.show_desktop.is_pending() => {
                self.model.tasks.retain(|t| t.pid == pid && t.id == id);
                self.action(crate::Action::MinimizeAll, ctx);
            }
            6 if unsafe { IsIconic(id as HWND) } == 0
                && !self.show_desktop.is_pending()
                && other.is_some() =>
            {
                log(
                    "PASS Show desktop minimized and restored the original shared FileWiz fixture.",
                );
                self.preview_windows("filewiz".into(), bar.center().x);
            }
            7 if self.model.panel == Panel::Previews && hit(popup.center()) && other.is_some() => {
                let count = self.previews.as_ref().unwrap().live_count();
                log(&format!(
                    "PASS grouped preview panel has two FileWiz windows and {count} live DWM thumbnails on the non-input desktop."
                ));
                self.action(
                    crate::Action::TaskMenu(
                        "filewiz".into(),
                        bar.center().x,
                        Some((other.unwrap(), extra_pid)),
                    ),
                    ctx,
                );
            }
            8 if self.model.panel == Panel::TaskMenu && hit(popup.center()) => {
                if self.previews.is_some() || self.app_menu.is_none() {
                    fail("Preview gallery survived the switch to a window menu");
                }
                let Some(other) = other else {
                    fail("Second fixture was lost before Close window")
                };
                self.check.task_id = other;
                self.action(
                    crate::Action::WindowOp(crate::tasks::ops::Op::Close, other, extra_pid),
                    ctx,
                );
            }
            9 if self.model.panel == Panel::Closed
                && !native::alive(self.check.task_id, extra_pid)
                && native::alive(id, pid) =>
            {
                log(
                    "PASS Close window closed only the requested FileWiz window after a preview-to-menu transition.",
                );
                log(
                    "PASS shared bar found the pre-existing FileWiz window, opened shortcuts, yielded the tray area and returned to Start.",
                );
                self.action(crate::Action::Settings, ctx);
            }
            10 if self.model.panel == Panel::Closed
                && hit(bar.center())
                && !hit(popup.center()) =>
            {
                let Some(settings) = self.model.tasks.iter().find(|t| {
                    t.pid == std::process::id()
                        && t.title == crate::settings::TITLE
                        && t.id != self.host.handle
                        && native::alive(t.id, t.pid)
                }) else {
                    return;
                };
                let hwnd = settings.id as HWND;
                let required = WS_CAPTION | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;
                let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
                let ex = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
                if style & required != required || ex & (WS_EX_TOOLWINDOW | WS_EX_TOPMOST) != 0 {
                    fail("Settings is not a resizable, ordinary desktop window.");
                }
                if tasks::ops::prepare_end(settings).is_ok() {
                    fail("Settings must never offer to kill the shell.");
                }
                self.check.task_id = settings.id;
                tasks::minimize(settings.id).unwrap_or_else(|e| fail(&e));
            }
            11 if unsafe { IsIconic(self.check.task_id as HWND) } != 0 => {
                self.action(crate::Action::SettingsPage("mouse"), ctx);
            }
            12 if unsafe { IsIconic(self.check.task_id as HWND) } == 0 && self.settings.open => {
                if !native::alive(self.check.task_id, std::process::id()) {
                    fail("Lost the original Settings window.");
                }
                self.panel(Panel::Quick);
            }
            13 if self.model.panel == Panel::Quick && hit(popup.center()) => {
                if !native::alive(self.check.task_id, std::process::id()) || !self.settings.open {
                    fail("Opening a taskbar panel closed the settings window.");
                }
                unsafe {
                    PostMessageW(self.check.task_id as HWND, WM_CLOSE, 0, 0);
                }
                self.panel(Panel::Closed);
            }
            14 if !native::alive(self.check.task_id, std::process::id())
                && !self.settings.open
                && hit(bar.center()) =>
            {
                log(
                    "PASS Settings used a separate resizable window, minimized and restored the same HWND, remained open alongside Quick settings, and closed without exiting the bar.",
                );
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            _ => return,
        }
        self.check.next();
    }
    pub(super) fn probe(&mut self, ctx: &egui::Context, bar: Rect, popup: Rect) {
        let t = self.check.at.elapsed();
        if self.capture {
            if t > Duration::from_secs(12) {
                fail("Timed out rendering the preview")
            }
            if !self.model.loaded
                || self.desktop.as_ref().is_none_or(|d| !d.loaded())
                || (!self.model.icons_loaded && t.as_secs() < 4)
                || t.as_millis() < 330
            {
                return;
            }
            let step = self.check.step;
            match step {
                0 => {
                    if self.check.capture(ctx, "desktop") {
                        self.panel(Panel::Start)
                    }
                }
                1 => {
                    if self.check.capture(ctx, "launcher") {
                        self.ui.query = "wiz".into()
                    }
                }
                2 => {
                    if self.check.capture(ctx, "search") {
                        self.panel(Panel::Settings)
                    }
                }
                3 => {
                    if self.check.capture(ctx, "settings") {
                        self.panel(Panel::Confirm)
                    }
                }
                4 => {
                    if self.check.capture(ctx, "enter") {
                        self.panel(Panel::Calendar)
                    }
                }
                5 => {
                    if self.check.capture(ctx, "calendar") {
                        self.panel(Panel::Quick)
                    }
                }
                6 if self.check.capture(ctx, "quick") => self.panel(Panel::Shortcuts),
                7 if self.check.capture(ctx, "shortcuts") => self.panel(Panel::Notifications),
                8 if self.check.capture(ctx, "notifications") => {
                    self.model.settings.select("taskbar");
                    self.panel(Panel::Settings)
                }
                9 if self.check.capture(ctx, "taskbar-settings") => {
                    self.model.settings.select("desktop");
                }
                10 if self.check.capture(ctx, "desktop-settings") => {
                    self.model.settings.select("icons");
                }
                11 if self.check.capture(ctx, "icon-settings") => {
                    // Render the live taskbar controls with a portable fixture.
                    // Never query or capture the machine's applied policy or paths.
                    self.model.shared = true;
                    self.model.shell_mode = crate::replacement::Status::Active;
                    self.model.signin = Some(shellwiz::signin::SignInStatus {
                        install: Err("Install with ShellWiz Setup to configure sign-in.".into()),
                        policy: Ok(shellwiz::signin::PolicyState::Unset),
                    });
                    self.model.settings.select("shell");
                }
                12 if self.check.capture(ctx, "shell-settings") => {
                    self.model.shared = false;
                    self.model.shell_mode = crate::replacement::Status::Preview;
                    self.model.signin = None;
                    self.action(
                        crate::Action::WindowGroup("filewiz".into(), bar.center().x),
                        ctx,
                    );
                }
                13 if self.check.capture(ctx, "window-picker") => {
                    self.preview_windows("filewiz".into(), bar.center().x);
                }
                14 if self.check.capture(ctx, "hover-previews") => {
                    self.action(
                        crate::Action::TaskMenu("filewiz".into(), bar.center().x, None),
                        ctx,
                    );
                }
                15 if self.check.capture(ctx, "task-menu") => {
                    self.panel(Panel::Mixer);
                }
                16 if self.check.capture(ctx, "audio-mixer") => {
                    self.panel(Panel::Network);
                }
                17 if self.check.capture(ctx, "network") => {
                    self.model.settings.select("home");
                    self.panel(Panel::Settings);
                }
                18 if self.check.capture(ctx, "settings-home") => {
                    self.panel(Panel::TrayApps);
                }
                19 if self.check.capture(ctx, "tray-apps") => {
                    self.tray_apps.sample_services();
                }
                20 if self.check.capture(ctx, "services") => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close)
                }
                _ => {}
            }
            return;
        }
        if !self.ready || self.mode != Mode::Shell {
            return;
        }
        // Explorer file-operation providers can spend up to a minute
        // unloading on a non-input desktop, even after fixture cleanup.
        // Require a successful process exit, with a bounded wait.
        let timeout = match self.check.step {
            7 => 30,
            8 => 90,
            _ => 12,
        };
        if t.as_secs() > timeout {
            self.check
                .abort(&format!("Timeout in step {}", self.check.step))
        }
        if t.as_millis() < 280 {
            return;
        }
        let id = self.host.handle;
        let px = ctx.pixels_per_point();
        let hit = |p: egui::Pos2| native::hit(id, (p.x * px) as i32, (p.y * px) as i32);
        match self.check.step {
            0 => {
                let r = native::positioned(id);
                log(&format!(
                    "Shell taskbar client {:?}, screen ({},{} → {},{}), {} apps, {} folders, desktop handle {}, shortcut {}",
                    native::dim(id),
                    r.left,
                    r.top,
                    r.right,
                    r.bottom,
                    self.model.apps.len(),
                    self.model.places.len(),
                    self.backdrop,
                    self.host.hotkey
                ));
                if !hit(bar.center()) || hit(popup.center()) {
                    fail("Collapsed bar region")
                }
                let tip = Rect::from_min_size(
                    bar.right_top() - egui::vec2(205., 70.),
                    egui::vec2(175., 55.),
                );
                self.host.shape(Panel::Closed, popup, px, Some(tip));
                if !hit(tip.center())
                    || hit(tip.left_center() - egui::vec2(15., 0.))
                    || !hit(bar.center())
                {
                    fail("Tooltip clipping or excess hit region")
                }
                self.host.shape(Panel::Closed, popup, px, None);
                if hit(tip.center()) {
                    fail("Hover region left behind")
                }
                log("Taskbar tooltip region opened and cleared.");
                if native::shell_window() != self.backdrop {
                    fail("ShellWiz did not own the registered desktop window")
                }
                log("Confirmed GetShellWindow matches the ShellWiz desktop process.");
                if self.model.places.is_empty() || self.model.apps.is_empty() {
                    fail("Empty catalog")
                }
                self.panel(Panel::Shortcuts);
                self.check.next();
            }
            1 if self.model.panel == Panel::Shortcuts => {
                if !hit(popup.center())
                    || !hit(bar.center())
                    || hit(popup.left_center() - egui::vec2(20., 0.))
                {
                    fail("Desktop shortcuts hit area")
                }
                log("Desktop shortcuts and bar native hit regions validated");
                self.action(crate::Action::Toggle, ctx);
                self.check.reset_clock();
            }
            1 => {
                if !hit(popup.center())
                    || !hit(bar.center())
                    || hit(popup.right_top() + egui::vec2(40., 40.))
                {
                    fail("Open Start hit area")
                }
                log("Start opened, bar and menu native hit regions validated");
                self.ui.query = "spacewiz.exe".to_owned();
                self.check.next()
            }
            2 => {
                if self.model.searching {
                    return;
                }
                if self.model.file_search && self.model.files.is_empty() {
                    fail("No indexed SpaceWiz result")
                }
                log(&format!("Indexed hits: {}", self.model.files.len()));
                let entry = crate::catalog::Entry {
                    label: "src".into(),
                    kind: crate::catalog::Kind::Folder,
                    path: std::env::current_dir().unwrap().join("src"),
                };
                self.action(crate::Action::Launch(entry), ctx);
                self.check.next();
            }
            3 => {
                let Some(target) = self.check.target.as_ref() else {
                    return;
                };
                let Some(task) = self
                    .model
                    .tasks
                    .iter()
                    .find(|t| t.app == "FileWiz" && native::alive(t.id, target.id()))
                else {
                    return;
                };
                self.check.task_id = task.id;
                if !self.check.owned() {
                    self.check.abort("Wrong test window owner")
                }
                if task.icon.is_none() {
                    if t.as_secs() > 7 {
                        self.check.abort("FileWiz did not supply a window icon");
                    }
                    return;
                }
                log("Isolated task found with a native icon");
                let fixture_pid = target.id();
                let picker =
                    crate::snap::verify_picker_image().unwrap_or_else(|e| self.check.abort(&e));
                shellwiz::save_screenshot("evidence/snap.png", &picker)
                    .unwrap_or_else(|e| self.check.abort(&e.to_string()));
                crate::snap::verify_window(task.id, fixture_pid)
                    .unwrap_or_else(|e| self.check.abort(&e));
                log("PASS snap and restore of the owned FileWiz fixture.");
                tasks::minimize(task.id).unwrap_or_else(|e| self.check.abort(&e));
                self.check.next()
            }
            4 => {
                if !self.check.owned() {
                    self.check.abort("Fixture exited early")
                }
                if unsafe { IsIconic(self.check.task_id as HWND) } == 0 {
                    return;
                }
                log("Window minimized, requesting restore");
                tasks::activate(self.check.task_id).unwrap_or_else(|e| self.check.abort(&e));
                self.check.next()
            }
            5 => {
                if !self.check.owned() {
                    self.check.abort("Fixture missing after restore")
                }
                if unsafe { IsIconic(self.check.task_id as HWND) } != 0 {
                    return;
                }
                let thread = unsafe {
                    GetWindowThreadProcessId(self.check.task_id as HWND, std::ptr::null_mut())
                };
                let mut info = GUITHREADINFO {
                    cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                    ..Default::default()
                };
                let active = unsafe { GetGUIThreadInfo(thread, &mut info) != 0 }
                    && info.hwndActive == self.check.task_id as HWND;
                if !active {
                    return;
                }
                log("Window restored and active on its thread");
                unsafe {
                    PostMessageW(self.check.task_id as HWND, WM_CLOSE, 0, 0);
                }
                self.check.next();
            }
            6 => {
                if self
                    .check
                    .target
                    .as_mut()
                    .unwrap()
                    .try_wait()
                    .ok()
                    .flatten()
                    .is_none()
                {
                    return;
                }
                log(&format!(
                    "FileWiz launched on the independent desktop, {} application icons, {} package entries",
                    self.model.app_icons.len(),
                    self.model
                        .apps
                        .iter()
                        .filter(|a| !a.path.is_absolute())
                        .count()
                ));
                self.check.target = Some(
                    crate::file_browser_command()
                        .unwrap()
                        .arg(std::env::current_dir().unwrap())
                        .arg("--verify-files")
                        .spawn()
                        .unwrap_or_else(|_| fail("FileWiz probe failed to start")),
                );
                self.check.next();
            }
            7 => {
                let Some(status) = self
                    .check
                    .target
                    .as_mut()
                    .unwrap()
                    .try_wait()
                    .ok()
                    .flatten()
                else {
                    return;
                };
                if !status.success() {
                    fail("FileWiz navigation failed")
                }
                let token = std::env::args()
                    .skip_while(|arg| arg != "--session-token")
                    .nth(1)
                    .unwrap();
                self.check.target = Some(
                    Command::new(std::env::current_exe().unwrap())
                        .args(["--verify-ops", "--session-token", &token])
                        .spawn()
                        .unwrap_or_else(|_| fail("Operation probe failed to start")),
                );
                self.check.next();
            }
            8 => {
                let Some(status) = self
                    .check
                    .target
                    .as_mut()
                    .unwrap()
                    .try_wait()
                    .unwrap_or_else(|_| fail("Cannot wait for the operation probe"))
                else {
                    return;
                };
                if !status.success() {
                    fail("FileWiz temporary operation checks failed");
                }
                log(
                    "PASS isolated shell, native menu, catalog, task icon, minimize, restore, close, FileWiz",
                );
                self.check.next();
                if crate::has("--standalone") {
                    let secondary_count = self
                        .bars
                        .as_mut()
                        .unwrap_or_else(|| fail("Missing standalone taskbar controller"))
                        .verify_secondaries()
                        .unwrap_or_else(|e| fail(&e));
                    log(&format!(
                        "PASS standalone shell has {secondary_count} verified secondary taskbars on the non-input desktop."
                    ));
                    crate::session::verify_recovery().unwrap_or_else(|e| fail(&e));
                } else {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close)
                }
            }
            _ => {}
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;

    #[test]
    fn failed_probe_closes_its_own_child() {
        // A child copy of this test has no UI, filesystem or profile access.
        const FIXTURE: &str = "SHELLWIZ_TEST_CHILD_WAIT";
        if std::env::var_os(FIXTURE).is_some() {
            std::thread::sleep(Duration::from_secs(8));
            return;
        }
        let mut probe = Probe::new();
        let child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "verify::tests::failed_probe_closes_its_own_child",
            ])
            .env(FIXTURE, "1")
            .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        probe.launched(child);
        probe.stop_fixture();
        let mut child = probe.target.take().unwrap();
        assert!(child.wait().is_ok_and(|status| !status.success()));
    }
}
