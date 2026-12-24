#![cfg_attr(windows, windows_subsystem = "windows")]
// The Windows session, backdrop and installer paths have no Linux counterpart yet.
#![cfg_attr(not(windows), allow(dead_code))]
//! ShellWiz, an experimental desktop with a shared Rust UI.
//!
//! Screens and state are shared. Each module that talks to the operating
//! system has one file per system with the same functions, so a missing
//! piece is a compile error. Windows keeps its files in place and Linux has
//! its versions in `src/linux`.
#[cfg(target_os = "linux")]
#[path = "linux/app_theme.rs"]
mod app_theme;
mod art;
#[cfg_attr(target_os = "linux", path = "linux/bars.rs")]
mod bars;
mod bindings;
#[cfg(target_os = "linux")]
mod center;
mod clock;
#[cfg(target_os = "linux")]
#[path = "linux/control.rs"]
mod control;
#[cfg_attr(target_os = "linux", path = "linux/current.rs")]
mod current;
#[cfg_attr(target_os = "linux", path = "linux/displays.rs")]
mod displays;
mod hover;
mod layouts;
mod machine;
mod mixer;
mod motion;
mod network;
mod notices;
mod settings;
#[cfg_attr(target_os = "linux", path = "linux/snap.rs")]
mod snap;
#[cfg(windows)]
mod snap_pref;
#[cfg(target_os = "linux")]
#[path = "linux/sound.rs"]
mod sound;
#[cfg(not(target_os = "linux"))]
mod system_controls;
use shellwiz::{catalog, files, log};
mod desktop;
#[cfg(target_os = "linux")]
mod desktop_icons;
#[cfg(target_os = "linux")]
#[path = "linux/desktop_picture.rs"]
mod desktop_picture;
mod display_controls;
mod model;
#[cfg_attr(target_os = "linux", path = "linux/native.rs")]
mod native;
#[cfg(windows)]
mod package_icon;
#[cfg(target_os = "linux")]
#[path = "linux/packages.rs"]
mod packages;
#[cfg(target_os = "linux")]
mod pages;
#[cfg(target_os = "linux")]
#[path = "linux/panel_guard.rs"]
mod panel_guard;
#[cfg(target_os = "linux")]
#[path = "linux/power.rs"]
mod power;
#[cfg(not(windows))]
mod power_menu;
mod rainbow;
#[cfg_attr(target_os = "linux", path = "linux/replacement.rs")]
mod replacement;
mod services;
#[cfg_attr(target_os = "linux", path = "linux/session.rs")]
mod session;
#[cfg_attr(target_os = "linux", path = "linux/show_desktop.rs")]
mod show_desktop;
#[cfg(not(windows))]
mod snap_picker;
mod sunset;
mod surfaces;
#[cfg_attr(target_os = "linux", path = "linux/tasks.rs")]
mod tasks;
#[cfg(target_os = "linux")]
#[path = "linux/themed_icon.rs"]
mod themed_icon;
mod tray;
mod tray_apps;
#[cfg_attr(target_os = "linux", path = "linux/tray_guard.rs")]
mod tray_guard;
#[cfg_attr(target_os = "linux", path = "linux/verify.rs")]
mod verify;
#[cfg(target_os = "linux")]
mod widgets;
#[cfg_attr(target_os = "linux", path = "linux/win_key.rs")]
mod win_key;
mod window;
#[cfg(target_os = "linux")]
#[path = "linux/wm.rs"]
mod wm;
use eframe::egui::{self, Rect, Ui, UiBuilder, pos2, vec2};
use model::{Action, Model, Panel, View};
use std::time::{Duration, Instant};
use std::{env, process::Command};

const KEYWIZ: &str = if cfg!(windows) {
    "KeyWiz.exe"
} else {
    "keywiz"
};
const BAR_H: f32 = 48.0;
const MENU_H: f32 = 610.0;
const MENU_W: f32 = 616.0;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Current,
    Secondary,
    Keys,
    Preview,
    Bar,
    Shell,
    Backdrop(isize, u32),
}
impl Mode {
    fn floating(self) -> bool {
        matches!(
            self,
            Self::Bar | Self::Shell | Self::Current | Self::Secondary | Self::Keys
        )
    }
    fn shared(self) -> bool {
        self.overlay() || matches!(self, Self::Keys | Self::Bar)
    }
    fn overlay(self) -> bool {
        matches!(self, Self::Current | Self::Secondary)
    }
    fn background(self) -> bool {
        matches!(self, Self::Backdrop(..))
    }
    fn session(self) -> bool {
        self == Self::Shell || self.background()
    }
    fn handles_win(self, verify: bool, capture: bool, native_start: bool) -> bool {
        cfg!(windows) && self == Self::Current && !verify && !capture && !native_start
    }
}
#[cfg(windows)]
fn report(err: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let text: Vec<u16> = err.encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            windows_sys::core::w!("ShellWiz"),
            MB_OK | MB_ICONERROR,
        );
    }
}
#[cfg(not(windows))]
fn report(err: &str) {
    eprintln!("ShellWiz: {err}");
}
fn main() {
    std::panic::set_hook(Box::new(|err| {
        log(&format!("Startup/runtime panic: {err}"))
    }));
    if let Err(e) = dispatch() {
        log(&e);
        if matches!(
            env::args().nth(1).as_deref(),
            None | Some(
                "--session"
                    | "--bar"
                    | "--current"
                    | "--live"
                    | "--keep-snap-assist"
                    | "--native-start"
                    | "--overlay"
                    | "--preview"
                    | "--desktop"
            )
        ) {
            report(&e)
        }
        std::process::exit(1)
    }
}
/// The included file browser, in the given folder or the home folder.
fn browse() -> Result<(), String> {
    let folder = env::args_os()
        .nth(2)
        .map(Into::into)
        .or_else(env::home_dir)
        .ok_or("Missing folder")?;
    native::init_dpi();
    files::run(folder)
}
fn has(name: &str) -> bool {
    env::args().any(|a| a == name)
}
fn is_preview_executable(path: &std::path::Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("ShellWiz-Preview.exe"))
}

#[cfg(windows)]
fn dispatch() -> Result<(), String> {
    let arg = env::args().nth(1);
    let offline_preview =
        arg.is_none() && env::current_exe().is_ok_and(|exe| is_preview_executable(&exe));
    let mode = match arg.as_deref() {
        Some("--snap-guard") => return snap_pref::run_guard(),
        Some("--tray-guard") => return tray_guard::run_guard(),
        Some("--verify-current") => return current::read_only_check(),
        Some("--verify-attach") => return session::verify_attach(),
        Some("--attach-probe") => {
            session::ensure_probe_desktop()?;
            Mode::Current
        }
        Some("--verify-keywiz") => return session::companion("KeyWiz.exe", "--verify-ui"),
        Some("--capture-setup") => return session::companion("ShellWizSetup.exe", "--capture"),
        Some("--keys") => Mode::Keys,
        Some("--listen-win") => return win_key::run_listener(),
        Some("--display-bar") => {
            if has("--verify-shell") {
                session::ensure_probe_desktop()?;
            }
            Mode::Secondary
        }
        Some("--current" | "--keep-snap-assist" | "--native-start" | "--overlay") => Mode::Current,
        Some("--preflight") => {
            session::check_watchdog_job()?;
            log("Current job allows a session watchdog.");
            return Ok(());
        }
        Some("--session-guard") => return session::run_guard(),
        Some("--session") => return session::run(false),
        Some("--timed-session") => return session::run_timed(),
        Some("--files") => return browse(),
        Some("--verify-ops") => {
            session::ensure_probe_desktop()?;
            shellwiz::ops_probe::run()?;
            log("PASS FileWiz finished verification and cleaned up its temporary fixtures.");
            return Ok(());
        }
        Some("--capture") => return session::capture(has("--left"), has("--compact")),
        Some("--render") => {
            session::ensure_probe_desktop()?;
            Mode::Preview
        }
        Some("--standalone-probe") => return session::standalone_probe(),
        Some("--verify-desktop") => return session::run_as_shell(true),
        Some("--desktop") => return session::run_as_shell(false),
        Some("--verify-session") => return session::run(true),
        Some("--shell") => Mode::Shell,
        Some("--backdrop") => {
            let hwnd = env::args()
                .nth(2)
                .and_then(|v| v.parse().ok())
                .ok_or("Missing parent window")?;
            let pid = env::args()
                .nth(3)
                .and_then(|v| v.parse().ok())
                .ok_or("Missing parent process")?;
            if !native::alive(hwnd, pid) {
                return Err("The taskbar is no longer available.".into());
            }
            Mode::Backdrop(hwnd, pid)
        }
        Some("--bar") => Mode::Bar,
        None if offline_preview => Mode::Preview,
        None if native::shell_window() == 0 => return session::run_as_shell(false),
        None => Mode::Current,
        Some("--preview" | "--compact") => Mode::Preview,
        _ => {
            return Err(
                "Unknown mode. Try --current, --overlay, --preview, --session, --desktop or --bar."
                    .into(),
            );
        }
    };
    start(
        mode,
        arg.as_deref() == Some("--attach-probe"),
        offline_preview,
    )
}

#[cfg(target_os = "linux")]
fn dispatch() -> Result<(), String> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    let mode = match arguments.first().map(String::as_str) {
        None | Some("--current" | "--live") => Mode::Current,
        Some("--manage-windows") => return session::manage_windows(),
        Some("--sign-in") => return session::sign_in(&arguments[1..]),
        Some("--session") => {
            session::join();
            Mode::Current
        }
        Some("--files") => return browse(),
        Some(panel_guard::OPTION) => return panel_guard::run(),
        Some("--display-bar") => Mode::Secondary,
        Some("--backdrop") => Mode::Backdrop(0, 0),
        Some("--preview" | "--compact" | "--render") => Mode::Preview,
        Some(_) => return current::remote(&arguments),
    };
    start(mode, false, false)
}

fn start(mode: Mode, attach: bool, offline_preview: bool) -> Result<(), String> {
    let instance = if !attach && matches!(mode, Mode::Current | Mode::Keys) {
        #[cfg(windows)]
        if current::explorer_bar() == 0 {
            return Err(
                "The shared taskbar needs Windows Explorer. Use --desktop on an empty desktop."
                    .into(),
            );
        }
        if mode == Mode::Keys && !shellwiz::keywiz::Settings::read()?.apply_when_closed {
            return Ok(());
        }
        let Some(lock) = current::Instance::claim(mode == Mode::Keys)? else {
            return Ok(());
        };
        Some(lock)
    } else {
        None
    };
    let verify = has("--verify-shell") || attach;
    let capture = has("--render");
    let compact = has("--compact");
    native::init_dpi();
    if verify || capture {
        log(&format!("Starting {mode:?}"))
    }
    let standalone = (mode == Mode::Shell && has("--standalone"))
        || (mode == Mode::Secondary && has(bars::STANDALONE_FLAG));
    let (bars, display) = if (standalone || (mode.overlay() && !verify)) && !capture {
        let (bars, display) = bars::Bars::new(mode == Mode::Secondary, standalone, verify)?;
        (Some(bars), display)
    } else {
        (None, None)
    };
    let screen = display.as_ref().map_or_else(native::primary, |d| d.bounds);
    let px = display
        .as_ref()
        .map_or_else(native::dpi, |d| d.dpi as f32 / 96.);
    let (width, height) = (
        (screen.right - screen.left) as f32 / px,
        (screen.bottom - screen.top) as f32 / px,
    );
    let mut viewport = egui::ViewportBuilder::default().with_icon(art::icon());
    let title = if mode.floating() {
        let h = (BAR_H + MENU_H + 22.).min(height);
        let b = if mode.overlay() || matches!(mode, Mode::Shell | Mode::Keys) {
            screen.bottom as f32 / px
        } else {
            native::work().bottom as f32 / px
        };
        viewport = viewport
            .with_inner_size([width, h])
            .with_position([screen.left as f32 / px, b - h])
            .with_resizable(false)
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(false);
        #[cfg(target_os = "linux")]
        {
            viewport = viewport
                .with_transparent(true)
                .with_window_type(egui::X11WindowType::Dock);
        }
        "ShellWiz Taskbar"
    } else if mode.background() {
        viewport = viewport
            .with_inner_size([width, height])
            .with_position([0., 0.])
            .with_resizable(false)
            .with_decorations(false)
            .with_window_level(egui::WindowLevel::AlwaysOnBottom)
            .with_taskbar(false)
            .with_active(false);
        #[cfg(target_os = "linux")]
        {
            viewport = viewport
                .with_transparent(true)
                .with_window_type(egui::X11WindowType::Desktop);
        }
        "ShellWiz Desktop"
    } else {
        let size = if compact {
            vec2(820., 615.)
        } else {
            vec2(1360f32.min(width - 72.), 820f32.min(height - 98.))
        };
        viewport = viewport
            .with_inner_size(size)
            .with_min_inner_size([650., 540.])
            .with_position([(width - size.x) / 2., (height - size.y) / 2. - 25.])
            .with_active(!capture);
        "ShellWiz"
    };
    let options = eframe::NativeOptions {
        viewport,
        centered: false,
        vsync: true,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |cc| {
            let isolated = verify || capture || offline_preview;
            let mut theme_error = None;
            if !isolated && matches!(mode, Mode::Current | Mode::Shell | Mode::Bar) {
                theme_error = wiz_ui::theme::initialize(wiz_ui::Product::ShellWiz)
                    .and_then(|_| wiz_ui::theme::read())
                    .err()
                    .map(|error| format!("Couldn’t load colors. {error}"));
            }
            shellwiz::configure_ui(&cc.egui_ctx, isolated);
            if capture {
                use wiz_ui::Product;
                let palette = if has("--left") {
                    Product::WatchWiz
                } else if compact {
                    Product::SpaceWiz
                } else {
                    Product::CoreWiz
                };
                wiz_ui::theme::apply(&cc.egui_ctx, Product::ShellWiz, Some(palette));
            }
            cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
            #[cfg(target_os = "linux")]
            native::wake_with(&cc.egui_ctx);
            let hwnd = native::hwnd(cc);
            let mut host = native::Host::new(
                hwnd,
                mode.floating(),
                mode == Mode::Shell || standalone,
                mode.background(),
                !isolated && !mode.background() && mode != Mode::Secondary,
                (mode.overlay() && !standalone) || mode == Mode::Keys,
                display,
            );
            #[cfg(windows)]
            if let Mode::Backdrop(parent, pid) = mode {
                if !native::alive(parent, pid) {
                    return Err("Lost the ShellWiz taskbar before desktop registration.".into());
                }
                native::claim_desktop(hwnd)?;
                log("Registered ShellWiz as the Windows shell desktop window");
            }
            #[cfg(windows)]
            if mode == Mode::Shell && !verify {
                native::monitor_shortcuts(&cc.egui_ctx, &host);
            }
            if mode.floating() {
                host.conceal(mode == Mode::Keys);
                host.shape(Panel::Closed, Rect::NOTHING, px, None);
            }
            let mut model = Model::new(
                &cc.egui_ctx,
                mode.session() || standalone,
                mode.background(),
                isolated,
            );
            model.shared = mode.shared() && !standalone;
            let replacement =
                replacement::Controller::new(mode, standalone, isolated, has(bars::OVERLAY_FLAG));
            model.shell_mode = replacement.status;
            model.theme_error = theme_error;
            model.hotkey = host.hotkey.into();
            let bindings = (mode.floating() && mode != Mode::Secondary && !verify)
                .then(|| bindings::Runtime::new(hwnd, mode.shared()));
            let win_key = if mode.handles_win(verify, capture, has("--native-start")) {
                match win_key::Listener::start(hwnd) {
                    Ok(listener) => Some(listener),
                    Err(error) => {
                        log(&format!("Windows key unavailable: {error}"));
                        model.message("Windows is handling Start. Use the Wiz Start shortcut.");
                        None
                    }
                }
            } else {
                None
            };
            #[cfg(windows)]
            if mode == Mode::Current
                && !verify
                && !has("--keep-snap-assist")
                && let Err(e) = snap_pref::start_guard()
            {
                model.message(e);
            }
            if capture && has("--left") {
                model.appearance.left = true;
                model.appearance.start_mark = model::StartMark::Spark;
                model.appearance.search = model::SearchStyle::Icon;
                model.appearance.clock_12h = true;
                model.appearance.storage = false;
                model.theme = 1;
            }
            #[cfg(not(windows))]
            let backdrop_pid = 0;
            #[cfg(windows)]
            let backdrop_pid = if mode == Mode::Shell {
                session::background(hwnd, verify)?
            } else {
                0
            };
            if mode == Mode::Bar && !host.reserved {
                log("Appbar reservation unavailable, using work area.")
            }
            #[cfg(target_os = "linux")]
            if matches!(mode, Mode::Current | Mode::Shell | Mode::Bar) && !verify && !capture {
                tray_apps::start(&cc.egui_ctx);
                notices::start(&cc.egui_ctx);
            }
            let (launch_tx, launch_rx) = std::sync::mpsc::channel();
            Ok(Box::new(App {
                replacement,
                win_key,
                bars,
                return_focus: None,
                bindings,
                current: Default::default(),
                snap: Default::default(),
                launch_tx,
                launch_rx,
                action_serial: 0,
                host,
                mode,
                model,
                desktop: (!mode.floating()).then(|| desktop::Desktop::new(capture)),
                ui: Default::default(),
                window_picker: None,
                previews: None,
                app_menu: None,
                hover: Default::default(),
                tray: Default::default(),
                tray_apps: Default::default(),
                settings: Default::default(),
                started: Instant::now(),
                ready: false,
                backdrop_pid,
                backdrop: 0,
                opened: Instant::now(),
                unfocused_start: None,
                show_desktop: Default::default(),
                verify,
                capture,
                check: verify::Probe::new(),
                last_wallpaper: None,
            }))
        }),
    )
    .map_err(|e| format!("Could not start the renderer. {e}"))?;
    drop(instance);
    if mode == Mode::Current
        && !verify
        && shellwiz::keywiz::Settings::read().is_ok_and(|s| s.apply_when_closed)
    {
        let _ = env::current_exe().and_then(|exe| Command::new(exe).arg("--keys").spawn());
    }
    if verify || capture {
        log(&format!("Closed {mode:?}"))
    }
    Ok(())
}
type LaunchResult = Result<Option<std::process::Child>, String>;

struct App {
    replacement: replacement::Controller,
    win_key: Option<win_key::Listener>,
    bars: Option<bars::Bars>,
    return_focus: Option<(isize, u32)>,
    bindings: Option<bindings::Runtime>,
    current: current::Desktop,
    snap: snap::Snap,
    launch_tx: std::sync::mpsc::Sender<(u64, LaunchResult)>,
    launch_rx: std::sync::mpsc::Receiver<(u64, LaunchResult)>,
    action_serial: u64,
    tray: tray::Tray,
    tray_apps: tray_apps::Flyout,
    settings: settings::Center,
    host: native::Host,
    mode: Mode,
    model: Model,
    desktop: Option<desktop::Desktop>,
    ui: surfaces::Surfaces,
    window_picker: Option<surfaces::WindowPicker>,
    previews: Option<surfaces::Previews>,
    app_menu: Option<surfaces::AppMenu>,
    hover: hover::Hover,
    started: Instant,
    ready: bool,
    backdrop_pid: u32,
    backdrop: isize,
    opened: Instant,
    unfocused_start: Option<isize>,
    show_desktop: show_desktop::ShowDesktop,
    verify: bool,
    capture: bool,
    check: verify::Probe,
    last_wallpaper: Option<usize>,
}
fn region(ui: &mut Ui, r: Rect, name: &str) -> Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(name)
            .max_rect(r)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(r.intersect(ui.clip_rect()));
    child
}
fn layout(r: Rect, panel: Panel, left: bool) -> (Rect, Rect) {
    let bar = Rect::from_min_max(
        pos2(r.left(), (r.bottom() - BAR_H).max(r.top())),
        r.right_bottom(),
    );
    let (width, height) = match panel {
        Panel::Quick => (355f32, 260f32),
        Panel::Mixer | Panel::Network => (412., 576.),
        Panel::TrayApps => (412., 546.),
        Panel::Shortcuts => (356., 252.),
        Panel::Notifications => (366., 400.),
        Panel::Calendar => (355., 394.),
        Panel::Confirm => (MENU_W, 337.),
        Panel::Settings => (744., 532.),
        #[cfg(not(windows))]
        Panel::Snap => snap_picker::SIZE,
        _ => (MENU_W, MENU_H),
    };
    let size = vec2(
        width.min(r.width() - 24.),
        height.min(bar.top() - r.top() - 20.),
    );
    let x = if matches!(
        panel,
        Panel::Calendar
            | Panel::Quick
            | Panel::Shortcuts
            | Panel::TrayApps
            | Panel::Notifications
            | Panel::Mixer
            | Panel::Network
    ) {
        r.right() - size.x - 12.
    } else if left {
        r.left() + 12.
    } else {
        (r.center().x - size.x / 2.).round()
    };
    let popup = Rect::from_min_size(pos2(x, bar.top() - 10. - size.y), size);
    (bar, popup)
}
fn file_browser_command() -> std::io::Result<Command> {
    let exe = env::current_exe()?;
    let standalone = exe.with_file_name(if cfg!(windows) {
        "FileWiz.exe"
    } else {
        "filewiz"
    });
    if standalone.is_file() {
        return Ok(Command::new(standalone));
    }
    // ShellWiz on its own still includes the file browser.
    let mut command = Command::new(exe);
    command.arg("--files");
    Ok(command)
}
fn launch_files(path: &std::path::Path) -> LaunchResult {
    let failed = |error: &dyn std::fmt::Display| format!("Couldn’t open FileWiz: {error}");
    let mut command = file_browser_command().map_err(|error| failed(&error))?;
    command.arg(path);
    #[cfg(windows)]
    return command.spawn().map(Some).map_err(|error| failed(&error));
    #[cfg(not(windows))]
    catalog::detach(command)
        .map(|()| None)
        .map_err(|error| failed(&error))
}
fn open_entry(entry: &catalog::Entry) -> LaunchResult {
    let files = entry.kind == catalog::Kind::App
        && entry
            .path
            .file_name()
            .is_some_and(|s| s.eq_ignore_ascii_case("explorer.exe"));
    if entry.kind == catalog::Kind::Folder || files {
        let path = if files {
            env::home_dir().ok_or("Home folder unavailable.")?
        } else {
            entry.path.clone()
        };
        launch_files(&path)
    } else {
        catalog::launch(entry).map(|_| None)
    }
}
impl App {
    fn panel_layout(&self, mut bounds: Rect) -> (Rect, Rect) {
        if self.mode == Mode::Preview {
            bounds.min.y += wiz_ui::header::HEIGHT;
        }
        let (bar, popup) = layout(bounds, self.model.panel, self.model.appearance.left);
        if self.model.panel == Panel::TaskMenu
            && let Some(menu) = &self.app_menu
        {
            return (bar, menu.rect(bar, bounds, &self.model.view()));
        }
        if self.model.panel == Panel::Previews
            && let Some(previews) = &self.previews
        {
            return (bar, previews.rect(bar, bounds, &self.model.view()));
        }
        if self.model.panel == Panel::Windows
            && let Some(picker) = &self.window_picker
        {
            return (bar, picker.rect(bar, bounds, &self.model.view()));
        }
        (bar, popup)
    }

    fn panel(&mut self, new: Panel) {
        if new != Panel::Settings && !self.settings.open {
            self.model.signin = None;
        }
        if self.model.panel != new {
            self.settings.dismiss_flyout();
            if self.model.panel == Panel::TrayApps {
                self.tray_apps = Default::default();
            }
        }
        let interactive = self.mode.overlay() || self.mode == Mode::Shell;
        if interactive && !self.verify && !self.capture {
            if new == Panel::Closed {
                if let Some((origin, pid)) = self.return_focus.take()
                    && tasks::foreground() == self.host.handle
                    && native::alive(origin, pid)
                {
                    native::focus(origin);
                }
            } else if self.model.panel == Panel::Closed {
                let origin = tasks::foreground();
                if origin != 0 && origin != self.host.handle {
                    self.return_focus = Some((origin, native::owner(origin)));
                }
            }
        }
        if new != Panel::Windows {
            self.window_picker = None;
        }
        if new != Panel::TaskMenu {
            self.app_menu = None;
        }
        self.hover
            .dismiss(self.previews.as_ref().map(surfaces::Previews::key));
        if new != Panel::Previews {
            self.previews = None;
        }
        self.model.panel = new;
        self.ui.reset();
        self.model.query("");
        self.opened = Instant::now();
        self.unfocused_start = None;
        if interactive && new != Panel::Closed {
            self.host.conceal(false);
            self.host.raise_without_focus();
        }
        let activate =
            !matches!(new, Panel::Closed | Panel::Previews) && !self.verify && !self.capture;
        if activate
            && !native::focus(self.host.handle)
            && interactive
            && matches!(new, Panel::Start | Panel::Windows | Panel::TaskMenu)
        {
            // Windows can refuse activation while a different application
            // owns the foreground. Leave a clickable menu in that case.
            self.unfocused_start = Some(tasks::foreground());
        }
    }
    fn preview_windows(&mut self, key: String, center_x: f32) {
        self.panel(Panel::Previews);
        self.previews = Some(surfaces::Previews::new(key, center_x));
    }

    fn preview_hover(&mut self, ctx: &egui::Context, bar: Rect, popup: Rect) {
        if self.verify
            || self.capture
            || !matches!(self.model.panel, Panel::Closed | Panel::Previews)
        {
            return;
        }
        let current = self.previews.as_ref().map(surfaces::Previews::key);
        if current.is_none() && self.ui.hovered_group.is_none() {
            self.hover = Default::default();
            return;
        }
        let pointer = if self.mode.floating() {
            self.host.pointer(ctx.pixels_per_point())
        } else {
            ctx.pointer_hover_pos()
        };
        let group = self
            .ui
            .hovered_group
            .take()
            .filter(|_| pointer.is_some_and(|p| bar.contains(p)));
        let over = pointer.is_some_and(|p| popup.contains(p));
        let change = self.hover.update(Instant::now(), group, current, over);
        if current.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        match change {
            hover::Change::Open(key, center) => self.preview_windows(key, center),
            hover::Change::Close => self.panel(Panel::Closed),
            hover::Change::Wait(delay) => {
                ctx.request_repaint_after(delay);
                return;
            }
            hover::Change::None => return,
        }
        ctx.request_repaint();
    }

    fn window_op(&self, op: tasks::ops::Op, id: isize, pid: u32) -> Result<(), String> {
        let task = self
            .model
            .tasks
            .iter()
            .find(|t| t.id == id && t.pid == pid)
            .ok_or("That window is no longer available.")?;
        tasks::ops::apply(op, task)
    }
    fn toggle_panel(&mut self, panel: Panel) {
        self.panel(if self.model.panel == panel {
            Panel::Closed
        } else {
            panel
        });
    }
    fn action(&mut self, action: Action, ctx: &egui::Context) {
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
    fn desktop_area(&mut self, ui: &mut Ui, area: Rect) -> Option<Action> {
        #[cfg(target_os = "linux")]
        if self.mode.background() {
            native::follow_desktop_look(ui.ctx());
        }
        let d = self.desktop.as_mut()?;
        d.prepare(
            ui.ctx(),
            self.model.theme,
            self.mode.background() && self.model.appearance.own_picture,
        );
        #[cfg(target_os = "linux")]
        if self.mode.background() && !d.ready() {
            return None;
        }
        let mut surface = area;
        if self.mode.background() {
            let v = native::virtual_screen();
            let pri = native::primary();
            let px = ui.ctx().pixels_per_point();
            let origin = area.min + vec2(-v.left as f32, -v.top as f32) / px;
            surface = Rect::from_min_size(origin, vec2(pri.right as f32, pri.bottom as f32) / px);
            if !d.paint_picture(ui, area, (v.left, v.top)) {
                d.paint(ui, area);
                d.paint(ui, surface);
            }
            surface.max.y -= BAR_H * native::dpi() / px;
        } else {
            d.paint(ui, area)
        }
        let mut layer = region(ui, surface, "wall");
        let showing = self.model.panel != Panel::Closed;
        if showing {
            layer.disable()
        }
        #[cfg(target_os = "linux")]
        if self.mode.background() {
            // Widgets are on top of the empty part, which takes clicks as well.
            let icons = d
                .icons
                .show(&mut layer, surface, &self.model, self.host.handle);
            return d.widgets(&mut layer, surface, &self.model).or(icons);
        }
        let result = d.ui(&mut layer, surface, &self.model, self.mode.background());
        if !showing { result } else { None }
    }
    fn snap_window(&mut self, command: snap::Command) {
        self.panel(Panel::Closed);
        if let Err(e) = self.snap.command(command) {
            self.model.message(e);
            self.panel(Panel::Start);
        }
    }
    /// Launch handlers can take an arbitrary amount of time. Keep the shell
    /// responsive and report failures on its own UI thread.
    fn work(&mut self, ctx: &egui::Context, work: impl FnOnce() -> LaunchResult + Send + 'static) {
        let tx = self.launch_tx.clone();
        let serial = self.action_serial;
        let wake = ctx.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("launch".into())
            .spawn(move || {
                let _ = tx.send((serial, work()));
                wake.request_repaint();
            })
        {
            self.model
                .message(format!("Couldn’t start a launch worker: {e}"));
            if !self.mode.background() {
                self.panel(Panel::Start);
            }
        }
    }
    fn shortcut(&mut self, key: shellwiz::keywiz::Action, ctx: &egui::Context) {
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
    /// Keeps the taskbar's settings and the wallpaper process in step.
    #[cfg(target_os = "linux")]
    fn handle_background(&mut self, ctx: &egui::Context) {
        if self.mode.background() {
            self.host.cover_desktop();
            if self.desktop.as_ref().is_some_and(|desktop| desktop.ready()) {
                self.host.cover_other_desktops();
            }
            if let Some(look) = native::desktop_look() {
                self.model.theme = self.model.appearance.apply_wallpaper_message(look);
            }
        } else if self.mode == Mode::Current && !self.verify && !self.capture {
            native::set_desktop_look(self.model.appearance.wallpaper_message(self.model.theme));
            if !session::own() {
                app_theme::follow(wiz_ui::theme::selected(ctx));
            } else if self.host.placed() {
                session::ready();
            }
        }
    }
    #[cfg(windows)]
    fn handle_background(&mut self, ctx: &egui::Context) {
        if let Mode::Backdrop(hwnd, pid) = self.mode {
            if !native::alive(hwnd, pid) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            if !self.ready && self.desktop.as_ref().is_some_and(|d| d.loaded()) && self.model.loaded
            {
                self.ready = true;
                native::wallpaper_ready(hwnd, self.host.handle);
                log("Wallpaper rendered and shortcuts ready");
            }
        }
        if self.mode == Mode::Shell {
            let candidate = native::wallpaper_window();
            // In standalone mode the controller starts both UI processes and
            // independently validates the shell window against its child handle.
            if self.backdrop_pid == 0 && candidate != 0 && candidate == native::shell_window() {
                self.backdrop_pid = native::owner(candidate);
            }
            if candidate != 0 && native::alive(candidate, self.backdrop_pid) {
                self.backdrop = candidate;
            }
            if self.backdrop != 0 && !native::alive(self.backdrop, self.backdrop_pid) {
                log("The wallpaper closed unexpectedly, leaving the independent desktop.");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            if !self.ready
                && self.backdrop != 0
                && self.model.loaded
                && self.started.elapsed() > Duration::from_millis(450)
            {
                if native::shell_window() != self.backdrop {
                    log("Desktop registration was lost before startup.");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                if let Err(e) = session::signal_ready() {
                    log(&e);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                self.ready = true;
                self.check.reset_clock();
                log("Shell ready on independent desktop");
            }
            let wallpaper = self.model.appearance.wallpaper_message(self.model.theme);
            if self.backdrop != 0 && self.last_wallpaper != Some(wallpaper) {
                native::notify(self.backdrop, wallpaper);
                self.last_wallpaper = Some(wallpaper);
            }
            if !self.ready && self.started.elapsed() > Duration::from_secs(22) {
                log("Timeout while waiting for the wallpaper and app catalog.");
                std::process::exit(2)
            }
        }
    }
}
impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // The taskbar window is taller than the bar. Windows clips it to a
        // region and other systems blend the empty part with the desktop.
        if cfg!(not(windows)) && (self.mode.floating() || self.mode.background()) {
            [0.; 4]
        } else {
            egui::Color32::from_rgba_unmultiplied(12, 12, 12, 180).to_normalized_gamma_f32()
        }
    }
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}
impl App {
    /// Draws the open panel.
    fn pane(&mut self, pane: &mut Ui) -> Option<Action> {
        match self.model.panel {
            Panel::Closed => None,
            Panel::Start => {
                let action = self.ui.menu(pane, &self.model.view());
                self.model.query(self.ui.file_query());
                action
            }
            Panel::Previews => {
                let destination = if self.capture { 0 } else { self.host.handle };
                self.previews
                    .as_mut()
                    .map_or(Some(Action::Dismiss), |gallery| {
                        gallery.show(pane, &self.model.view(), destination)
                    })
            }
            Panel::TaskMenu => self
                .app_menu
                .as_mut()
                .map_or(Some(Action::Dismiss), |menu| {
                    menu.show(pane, &self.model.view())
                }),
            Panel::Windows => self
                .window_picker
                .as_mut()
                .map_or(Some(Action::Dismiss), |picker| {
                    picker.show(pane, &self.model.view())
                }),
            Panel::TrayApps => self.tray_apps.show(
                pane,
                self.model.shared,
                self.capture,
                self.model.appearance.sunset_icons,
            ),
            Panel::Shortcuts => {
                let mut view = self.model.view();
                // Render the shared bar's complete shortcuts in the capture harness.
                if self.capture {
                    view.shared = true;
                }
                desktop::shortcuts(pane, &view)
            }
            Panel::Notifications => {
                self.model.notifications.show(pane);
                None
            }
            Panel::Quick => self.tray.quick(pane),
            Panel::Network | Panel::Mixer => {
                self.settings.flyout(pane, self.model.panel, self.capture)
            }
            Panel::Calendar => {
                self.tray.calendar(pane);
                None
            }
            _ => desktop::options(pane, &mut self.model),
        }
    }

    fn draw(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let r = ui.max_rect();
        if self.win_key.as_mut().is_some_and(win_key::Listener::exited) {
            self.win_key = None;
            self.model
                .message("Windows is handling Start. Use the Wiz Start shortcut.");
        }
        #[cfg(target_os = "linux")]
        if let Some(bars) = &mut self.bars {
            bars.desktop = self.model.appearance.own_desktop
                && self.mode == Mode::Current
                && !self.verify
                && desktop::can_replace();
        }
        if self
            .bars
            .as_mut()
            .is_some_and(|bars| !bars.poll(&mut self.host))
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        self.host
            .check(self.mode.floating(), self.mode.background());
        motion::follow(&ctx, self.verify || self.capture);
        let prepare_sample = self.capture && !self.model.loaded;
        self.model.poll(&ctx, self.host.handle);
        if prepare_sample && self.model.loaded {
            // Show both Wiz product marks and Windows art on the six visible fixture pins.
            let sample = [
                "SearchWiz",
                "Notepad",
                "Calculator",
                "FileWiz",
                "Task Manager",
                "Windows Terminal",
            ];
            self.model.pins.sort_by_key(|entry| {
                sample
                    .iter()
                    .position(|label| *label == entry.label)
                    .unwrap_or(sample.len())
            });
        }
        if let Err(message) = self.show_desktop.poll() {
            self.model.message(message);
        }
        if self.show_desktop.is_pending() {
            ctx.request_repaint_after(Duration::from_millis(32));
        }
        if let Some(bindings) = &mut self.bindings {
            if let Some(e) = bindings.poll() {
                self.model.message(e);
            }
            if self.model.hotkey != bindings.start {
                self.model.hotkey.clone_from(&bindings.start);
            }
            if self.mode == Mode::Keys
                && (current::Instance::bar_running() || !bindings.background_enabled())
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }
        if (self.bindings.is_some() || self.mode == Mode::Secondary)
            && let Some(e) = self.snap.update(&ctx, self.host.session)
        {
            self.model.message(e);
        }
        if self.bindings.is_some()
            && let Some(key) = bindings::pending()
        {
            self.shortcut(key, &ctx);
        }
        while let Ok((serial, result)) = self.launch_rx.try_recv() {
            match result {
                Ok(Some(child)) if self.verify => self.check.launched(child),
                Err(message) => {
                    self.model.message(message);
                    // A slow launch can fail after the user has switched apps.
                    // Keep the notice without pulling them back into Start.
                    if serial == self.action_serial
                        && !self.mode.background()
                        && self.model.panel == Panel::Closed
                        && tasks::foreground() == self.host.handle
                    {
                        self.panel(Panel::Start);
                    }
                }
                _ => {}
            }
        }
        if self.capture {
            self.model.tasks.clear();
            if matches!(
                self.model.panel,
                Panel::Windows | Panel::Previews | Panel::TaskMenu
            ) {
                for (i, title) in ["Projects", "Downloads", "Vacation photos"]
                    .into_iter()
                    .enumerate()
                {
                    self.model.tasks.push(tasks::Task {
                        id: (i + 1) as isize,
                        pid: 0,
                        title: title.into(),
                        app: "FileWiz".into(),
                        package: None,
                        sunset_id: None,
                        icon: None,
                        minimized: i == 1,
                    });
                }
                self.model.active = 1;
            }
        }
        if self.mode == Mode::Current && native::win_start_requested() {
            self.action(Action::Toggle, &ctx);
        }
        match native::toggle_requested() {
            code if matches!(self.mode, Mode::Current | Mode::Shell)
                && code == bars::EXIT as i32 =>
            {
                self.action(Action::Exit, &ctx)
            }
            code if matches!(self.mode, Mode::Current | Mode::Shell)
                && code == bars::SHOW_DESKTOP as i32 =>
            {
                self.action(Action::MinimizeAll, &ctx)
            }
            31 if self.mode == Mode::Shell => self.action(Action::Notifications, &ctx),
            32 if self.mode == Mode::Shell => self.action(Action::SnapLayouts, &ctx),
            33 if self.mode == Mode::Shell => self.snap_window(snap::Command::Left),
            34 if self.mode == Mode::Shell => self.snap_window(snap::Command::Right),
            35 if self.mode == Mode::Shell => self.snap_window(snap::Command::Maximize),
            36 if self.mode == Mode::Shell => self.snap_window(snap::Command::Restore),
            1 => self.action(Action::Toggle, &ctx),
            2 => self.open_settings(&ctx, None),
            9 => self.open_settings(&ctx, Some("network")),
            10 => self.open_settings(&ctx, Some("sound")),
            3 if self.mode == Mode::Shell => {
                if let Some(home) = self.model.places.first().cloned() {
                    self.action(Action::Launch(home), &ctx)
                }
            }
            4 if self.mode == Mode::Shell => self.action(Action::MinimizeAll, &ctx),
            6 if self.mode == Mode::Shell => self.open_settings(&ctx, None),
            #[cfg(target_os = "linux")]
            code if desktop::page_of_code(code as usize).is_some() => {
                self.open_settings(&ctx, desktop::page_of_code(code as usize));
            }
            t @ 0x100..=0x17f if self.mode.background() => {
                self.model.theme = self.model.appearance.apply_wallpaper_message(t as usize);
            }
            _ => {}
        }
        if self.model.shared
            && !self.capture
            && let Err(e) = self.current.poll(
                &mut self.host,
                &ctx,
                self.mode == Mode::Keys,
                self.model.panel == Panel::Closed,
                self.replacement.active(),
            )
        {
            self.model.message(e);
            self.panel(Panel::Start);
        }
        if !self.mode.background()
            && self.model.panel != Panel::Confirm
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Comma))
        {
            self.open_settings(&ctx, None);
        }
        // Preview is an ordinary window. Shell and taskbar modes keep their native layout.
        if self.mode == Mode::Preview {
            let response = wiz_ui::Header::new(wiz_ui::Product::ShellWiz).show_inside(ui, |bar| {
                bar.leading(|ui| ui.label("Desktop preview"));
                bar.trailing(|ui| {
                    ui.add(wiz_ui::Button::icon(
                        wiz_ui::icons::Icon::Settings,
                        "Settings (Ctrl+,)",
                    ))
                })
            });
            if response.clicked() {
                self.open_settings(&ctx, None);
            }
        }
        let (bar, popup) = self.panel_layout(r);
        let showing = self.model.panel != Panel::Closed;
        if showing && !self.capture && !self.verify {
            let escape = ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                && !(self.model.panel == Panel::Start && self.ui.back_from_search());
            let outside = ctx.input(|i| {
                i.pointer.any_pressed()
                    && i.pointer
                        .interact_pos()
                        .is_some_and(|p| !popup.contains(p) && !bar.contains(p))
            });
            let focused = ctx.input(|i| i.focused);
            if focused {
                self.unfocused_start = None;
            }
            let lost = self.model.panel != Panel::Previews
                && !focused
                && self.opened.elapsed() > Duration::from_millis(320)
                && self.unfocused_start.is_none_or(|origin| {
                    tasks::foreground() != origin || self.opened.elapsed() > Duration::from_secs(8)
                });
            if escape || outside || lost {
                self.panel(Panel::Closed)
            }
        }
        let mut action = None;
        if self.mode.floating() {
            if self.host.session {
                let active = tasks::foreground();
                let app = self
                    .model
                    .tasks
                    .iter()
                    .any(|task| task.id == active && !task.minimized)
                    .then_some(active);
                self.host
                    .yield_to_app(self.model.panel, app, ctx.pixels_per_point());
            }
        } else {
            let area = if self.mode.background() {
                r
            } else {
                Rect::from_min_max(
                    pos2(r.min.x, r.min.y + wiz_ui::header::HEIGHT),
                    bar.right_top(),
                )
            };
            action = self.desktop_area(ui, area);
        }
        if !self.mode.background() {
            let mut strip = region(ui, bar, "taskbar");
            self.tray
                .set_live_volume_wheel(self.mode.overlay() && !self.verify && !self.capture);
            action = self
                .ui
                .bar(
                    &mut strip,
                    &self.model.view(),
                    &mut self.tray,
                    self.window_picker.as_mut(),
                )
                .or(action);
            let entered = wiz_ui::motion::enter(&ctx, "panel", self.model.panel as u8);
            if self.model.panel != Panel::Closed {
                if !self.mode.floating() {
                    ui.painter().rect_filled(
                        popup.expand(3.),
                        15,
                        egui::Color32::from_black_alpha(30),
                    );
                }
                let mut pane = region(ui, popup, "popup");
                let chosen = motion::panel(&mut pane, popup, entered, |pane| self.pane(pane));
                action = chosen.or(action);
            }
        }
        #[cfg(target_os = "linux")]
        let banner = (!self.mode.background())
            .then(|| notices::banners(&ctx, Rect::from_min_max(r.min, bar.right_top())))
            .flatten();
        if self.mode.floating() {
            let extra = native::tooltip_bounds(&ctx);
            #[cfg(target_os = "linux")]
            let extra = extra.into_iter().chain(banner);
            self.host
                .shape(self.model.panel, popup, ctx.pixels_per_point(), extra);
            self.replacement.sync(
                &self.host,
                self.model.appearance.replace_taskbar,
                self.current.handing_off(),
            );
            self.model.shell_mode = self.replacement.status;
        }
        if let Some(a) = action {
            self.action(a, &ctx)
        } else if self.mode.floating() || self.mode == Mode::Preview {
            self.preview_hover(&ctx, bar, popup);
        }
        if self.settings.open
            && let Some(a) = self.settings.window(&ctx, &mut self.model)
        {
            self.action(a, &ctx);
        }
        if self.mode.session() || cfg!(target_os = "linux") {
            self.handle_background(&ctx)
        }
        #[cfg(windows)]
        if self.verify && self.mode == Mode::Current {
            self.probe_attach(&ctx, bar, popup);
        }
        if (self.verify && self.mode == Mode::Shell) || self.capture {
            self.probe(&ctx, bar, popup)
        }
        #[cfg(windows)]
        if self.mode == Mode::Shell && self.ready && has("--timed") {
            self.demo(&ctx)
        }
        ctx.request_repaint_after(Duration::from_millis(if self.mode.background() {
            // Widgets are slow, and changes in the settings wake the desktop.
            if cfg!(target_os = "linux") && self.started.elapsed().as_secs() > 15 {
                2000
            } else {
                700
            }
        } else if self.capture || self.verify {
            70
        } else if self.model.panel != Panel::Closed {
            100
        } else {
            210
        }));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[cfg(windows)]
    fn offline_preview_executable_is_matched_by_case_insensitive_basename() {
        use std::path::Path;

        assert!(is_preview_executable(Path::new(
            r"C:\Preview files\SHELLWIZ-preview.EXE"
        )));
        assert!(!is_preview_executable(Path::new(
            r"C:\ShellWiz-Preview.exe\ShellWiz.exe"
        )));
        assert!(!is_preview_executable(Path::new(
            "ShellWiz-Preview.exe.old"
        )));
    }

    #[test]
    #[cfg(windows)]
    fn only_a_live_shared_taskbar_owns_the_windows_key() {
        assert!(Mode::Current.handles_win(false, false, false));
        assert!(!Mode::Current.handles_win(true, false, false));
        assert!(!Mode::Current.handles_win(false, true, false));
        assert!(!Mode::Current.handles_win(false, false, true));
        for mode in [
            Mode::Secondary,
            Mode::Keys,
            Mode::Preview,
            Mode::Shell,
            Mode::Bar,
            Mode::Backdrop(1, 2),
        ] {
            assert!(!mode.handles_win(false, false, false));
        }
    }
    #[test]
    fn panels_fit_above_bar() {
        for (w, h) in [(640., 510.), (820., 615.), (2560., 1440.), (3840., 2160.)] {
            let r = Rect::from_min_size(pos2(0., 0.), vec2(w, h));
            for p in [
                Panel::Start,
                Panel::Settings,
                Panel::Confirm,
                Panel::Quick,
                Panel::Network,
                Panel::Mixer,
                Panel::TrayApps,
                Panel::Calendar,
                Panel::Shortcuts,
                Panel::Notifications,
            ] {
                let (bar, popup) = layout(r, p, false);
                let (_, aligned) = layout(r, p, true);
                assert!(r.contains_rect(aligned));
                if p == Panel::Start {
                    assert_eq!(aligned.left(), 12.);
                }
                assert!(r.contains_rect(popup) && r.contains_rect(bar));
                assert!(bar.top() - popup.bottom() >= 9.9);
            }
        }
    }
}

#[cfg(test)]
mod ui_tests;
