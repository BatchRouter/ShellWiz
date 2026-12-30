#![cfg_attr(windows, windows_subsystem = "windows")]
// The Windows session, backdrop and installer paths have no Linux counterpart yet.
#![cfg_attr(not(windows), allow(dead_code))]
//! ShellWiz, an experimental desktop with a shared Rust UI.
//!
//! Screens and state are shared. Each module that talks to the operating
//! system has one file per system with the same functions, so a missing
//! piece is a compile error. Windows keeps its files in place and Linux has
//! its versions in `src/linux`.
mod access;
mod app;
#[cfg(target_os = "linux")]
#[path = "linux/app_theme.rs"]
mod app_theme;
mod art;
#[cfg(target_os = "linux")]
#[path = "linux/autostart.rs"]
mod autostart;
mod bar_edge;
mod bar_hide;
mod bar_keys;
mod bar_size;
#[cfg_attr(target_os = "linux", path = "linux/bars.rs")]
mod bars;
mod bindings;
mod calculator;
#[cfg(windows)]
mod chrome;
mod civil;
#[cfg(target_os = "linux")]
#[path = "linux/cleanup.rs"]
mod cleanup;
mod codes;
#[cfg(target_os = "linux")]
#[path = "linux/qt_theme.rs"]
mod qt_theme;
// Other systems have only a few of the pages that use it.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod center;
mod clips;
mod clock;
mod commands;
#[cfg(target_os = "linux")]
#[path = "linux/control.rs"]
mod control;
#[cfg(any(target_os = "linux", windows))]
mod corners;
#[cfg_attr(target_os = "linux", path = "linux/current.rs")]
mod current;
#[cfg(target_os = "linux")]
#[path = "linux/data_used.rs"]
mod data_used;
mod depth;
#[cfg_attr(target_os = "linux", path = "linux/displays.rs")]
mod displays;
#[cfg(target_os = "linux")]
mod emoji;
mod file_windows;
mod hover;
mod keeper;
mod layouts;
mod learned;
mod looks;
mod machine;
mod mark;
mod mixer;
mod motion;
mod network;
#[cfg_attr(not(windows), allow(dead_code))] // The window manager uses the rest.
mod night;
mod night_light;
mod notices;
mod settings;
#[cfg(target_os = "linux")]
mod shots;
#[cfg_attr(target_os = "linux", path = "linux/snap.rs")]
mod snap;
#[cfg(windows)]
mod snap_pref;
#[cfg(target_os = "linux")]
#[path = "linux/sound.rs"]
mod sound;
mod sounds;
mod spring;
#[cfg(not(target_os = "linux"))]
mod system_controls;
use shellwiz::{catalog, log};
#[cfg(windows)]
#[path = "windows/dates.rs"]
mod dates;
#[cfg(target_os = "linux")]
#[path = "linux/deeds.rs"]
mod deeds;
mod desktop;
#[cfg(target_os = "linux")]
mod desktop_icons;
#[cfg(target_os = "linux")]
#[path = "linux/desktop_picture.rs"]
mod desktop_picture;
mod display_controls;
#[cfg(windows)]
#[path = "windows/elevate.rs"]
mod elevate;
mod events;
#[cfg(target_os = "linux")]
#[path = "linux/file_chooser.rs"]
mod file_chooser;
#[cfg(target_os = "linux")]
#[path = "linux/input_settings.rs"]
mod input_settings;
#[cfg(target_os = "linux")]
#[path = "linux/lock_news.rs"]
mod lock_news;
mod model;
#[cfg_attr(target_os = "linux", path = "linux/native.rs")]
mod native;
#[cfg(target_os = "linux")]
#[path = "linux/old_links.rs"]
mod old_links;
#[cfg(windows)]
mod package_icon;
#[cfg(target_os = "linux")]
#[path = "linux/packages.rs"]
mod packages;
mod pages;
#[cfg(target_os = "linux")]
#[path = "linux/panel_guard.rs"]
mod panel_guard;
mod panels;
mod pointer;
#[cfg(target_os = "linux")]
#[path = "linux/portal_setup.rs"]
mod portal_setup;
#[cfg(target_os = "linux")]
#[path = "linux/power.rs"]
mod power;
#[cfg(not(windows))]
mod power_menu;
mod rainbow;
#[cfg(target_os = "linux")]
mod record;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
#[path = "windows/renew.rs"]
mod renew;
#[cfg_attr(target_os = "linux", path = "linux/replacement.rs")]
mod replacement;
mod screen_keys;
mod services;
#[cfg_attr(target_os = "linux", path = "linux/session.rs")]
mod session;
#[cfg(target_os = "linux")]
#[path = "linux/session_keys.rs"]
mod session_keys;
#[cfg_attr(target_os = "linux", path = "linux/show_desktop.rs")]
mod show_desktop;
mod sizes;
mod sketch;
#[cfg(not(windows))]
mod snap_picker;
mod sunset;
mod surfaces;
#[cfg(target_os = "linux")]
#[path = "linux/swipes.rs"]
mod swipes;
#[cfg_attr(target_os = "linux", path = "linux/tasks.rs")]
mod tasks;
#[cfg(debug_assertions)]
mod text_check;
#[cfg(target_os = "linux")]
#[path = "linux/themed_icon.rs"]
mod themed_icon;
mod tile;
#[cfg(target_os = "linux")]
mod timers;
mod tray;
mod tray_apps;
#[cfg_attr(target_os = "linux", path = "linux/tray_guard.rs")]
mod tray_guard;
#[cfg(target_os = "linux")]
#[path = "linux/trial.rs"]
mod trial;
#[cfg_attr(target_os = "linux", path = "linux/verify.rs")]
mod verify;
#[cfg(any(target_os = "linux", test))]
mod video;
#[cfg(target_os = "linux")]
#[path = "linux/video.rs"]
mod video_wall;
mod wallpapers;
#[cfg(target_os = "linux")]
mod widgets;
#[cfg_attr(target_os = "linux", path = "linux/win_key.rs")]
mod win_key;
mod window;
mod window_sets;
#[cfg(target_os = "linux")]
#[path = "linux/wm.rs"]
mod wm;
mod zone_table;
mod zones;
#[cfg(windows)]
use app::file_browser_command;
use app::{App, launch_files, region};
use eframe::egui::{self, Rect, Ui, UiBuilder, pos2, vec2};
use model::{Action, Model, Panel, View};
use std::time::{Duration, Instant};
use std::{env, process::Command};

const KEYWIZ: &str = if cfg!(windows) {
    "KeyWiz.exe"
} else {
    "keywiz"
};
/// The height of the taskbar that was chosen.
fn bar_h() -> f32 {
    bar_size::chosen().measures().height
}
const MENU_H: f32 = 610.0;
const MENU_W: f32 = 616.0;
/// The part of the taskbar window above the bar, where panels open.
const PANEL_ROOM: f32 = MENU_H + 22.0;
/// The same beside a bar on the left or the right.
#[cfg(target_os = "linux")]
const SIDE_ROOM: f32 = MENU_W + 22.0;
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
    fn binds_host_shortcuts(self, isolated: bool) -> bool {
        !isolated && !matches!(self, Self::Preview | Self::Secondary | Self::Backdrop(..))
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
    keeper::begin();
    std::panic::set_hook(Box::new(|err| log(&format!("Panic: {err}"))));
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
fn has(name: &str) -> bool {
    env::args_os().any(|a| a == name)
}
fn is_preview_executable(path: &std::path::Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("ShellWiz-Preview.exe"))
}

#[cfg(windows)]
fn dispatch() -> Result<(), String> {
    let arg = env::args().nth(1);
    if arg.is_none()
        && env::current_exe().is_ok_and(|exe| {
            exe.file_name()
                .is_some_and(|name| name.eq_ignore_ascii_case("ShellWiz-Window-Style.exe"))
        })
    {
        return chrome::preview();
    }
    let offline_preview =
        arg.is_none() && env::current_exe().is_ok_and(|exe| is_preview_executable(&exe));
    let mode = match arg.as_deref() {
        Some("--window-style") => return chrome::preview(),
        Some("--verify-chrome") => return session::verify_chrome(),
        Some("--chrome-fixture") => return chrome::probe::fixture(),
        Some("--chrome-probe") => return chrome::probe::run(),
        Some("--snap-guard") => return snap_pref::run_guard(),
        Some("--tray-guard") => return tray_guard::run_guard(),
        // For setup, when everything of ours was ended by force before.
        Some("--give-back") => {
            return tray_guard::show_left().and(snap_pref::restore_saved());
        }
        Some(keeper::notice::OPTION) => return keeper::notice::show(),
        Some(elevate::OPTION) => {
            let rest: Vec<_> = env::args().skip(2).collect();
            return pages::as_administrator(&rest);
        }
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
        #[cfg(windows)]
        Some("--listen-codes") => return codes::run_listener(),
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
        Some("--files") => return file_windows::browse(),
        Some("--view") => return file_windows::view(),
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
        Some("--preview" | "--compact" | "--settings") => Mode::Preview,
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
    if let Some(followed) = old_links::follow() {
        return followed;
    }
    // The name of a file can have bytes that are no text.
    let text = |argument: std::ffi::OsString| argument.to_string_lossy().into_owned();
    let arguments: Vec<_> = env::args_os().skip(1).map(text).collect();
    let mode = match arguments.first().map(String::as_str) {
        None | Some("--current" | "--live") => Mode::Current,
        Some("--manage-windows") => return session::manage_windows(),
        Some("--sign-in") => return session::sign_in(&arguments[1..]),
        Some(session::SIGNED_OUT) => return session::signed_out(),
        Some("--session") => {
            session::join();
            Mode::Current
        }
        Some("--files") => return file_windows::browse(),
        Some("--view") => return file_windows::view(),
        // The window for other apps, and what answers them without a taskbar.
        Some("--open-save") => return file_windows::choose(),
        Some("--old-file-window") => return file_chooser::old_window(),
        Some(shots::OPTION) => return shots::run(&arguments[1..]),
        Some(panel_guard::OPTION) => return panel_guard::run(),
        Some(trial::OPTION) => trial::run(),
        Some(trial::window::ASK) => return trial::window::ask(),
        Some(trial::window::OVER) => return trial::window::over(),
        Some(keeper::notice::OPTION) => return keeper::notice::show(),
        Some("--display-bar") => Mode::Secondary,
        Some("--backdrop") => {
            if let Err(error) = desktop_icons::catch_signals() {
                log(&format!("Closing after work on files: {error}"));
            }
            Mode::Backdrop(0, 0)
        }
        // KeyWiz asks for this when shortcuts should stay after ShellWiz closes.
        Some("--keys") => {
            return Err(
                "Shortcuts work while ShellWiz is running. Keeping them after it is closed is not available on this system."
                    .into(),
            );
        }
        Some("--preview" | "--compact" | "--render") => Mode::Preview,
        Some(_) => return current::remote(&arguments),
    };
    start(mode, false, false)
}

fn start(mode: Mode, attach: bool, offline_preview: bool) -> Result<(), String> {
    if !attach && mode == Mode::Current && keeper::wanted() {
        return keeper::keep();
    }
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
    // Asked before anything is saved or logged.
    #[cfg(target_os = "linux")]
    let welcome = mode == Mode::Current && !verify && !capture && pages::first_start();
    let compact = has("--compact");
    native::init_dpi();
    keeper::crash_if_asked(match mode {
        Mode::Secondary => "bar",
        Mode::Backdrop(..) => "desktop",
        _ => "taskbar",
    });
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
        let h = (bar_h() + PANEL_ROOM).min(height);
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
    wiz_ui::start::open(
        title,
        options,
        Box::new(move |cc| {
            let isolated = verify || capture || offline_preview;
            // In our own session it starts once the window manager is heard.
            if cfg!(windows) && !isolated && matches!(mode, Mode::Current | Mode::Shell) {
                night_light::start(&cc.egui_ctx);
            }
            let mut theme_error = None;
            // Safe mode leaves out what most often breaks.
            let safe = keeper::safe();
            if !isolated && !safe && matches!(mode, Mode::Current | Mode::Shell | Mode::Bar) {
                theme_error = wiz_ui::theme::initialize(wiz_ui::Product::ShellWiz)
                    .and_then(|_| wiz_ui::theme::read())
                    .err()
                    .map(|error| format!("Couldn’t load colors. {error}"));
            }
            shellwiz::configure_ui(&cc.egui_ctx, isolated || safe);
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
            cc.egui_ctx.add_plugin(access::Names);
            #[cfg(target_os = "linux")]
            native::wake_with(&cc.egui_ctx);
            #[cfg(target_os = "linux")]
            if mode.background() {
                desktop_icons::when_asked(&cc.egui_ctx);
            }
            let hwnd = native::hwnd(cc);
            let mut host = native::Host::new(
                hwnd,
                mode.floating(),
                mode == Mode::Shell || standalone,
                mode.background(),
                mode.binds_host_shortcuts(isolated),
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
            if mode == Mode::Current && !verify {
                let guarded = if has("--keep-snap-assist") {
                    snap_pref::restore_saved()
                } else {
                    snap_pref::start_guard()
                };
                if let Err(e) = guarded {
                    model.message(e);
                }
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
                if !safe {
                    tray_apps::start(&cc.egui_ctx);
                    // After a crash loop, apps keep the window from before.
                    file_chooser::start();
                }
                notices::start(&cc.egui_ctx);
                timers::start(&cc.egui_ctx);
                data_used::start();
                cleanup::start();
            }
            let (launch_tx, launch_rx) = std::sync::mpsc::channel();
            #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
            let mut app = App {
                #[cfg(windows)]
                styling: (mode == Mode::Current && !isolated && !safe)
                    .then(chrome::Styling::default),
                replacement,
                win_key,
                bars,
                return_focus: None,
                opener: None,
                enter_panel: false,
                bindings,
                current: Default::default(),
                tiled: None,
                waiting: Default::default(),
                snap: Default::default(),
                launch_tx,
                launch_rx,
                action_serial: 0,
                host,
                mode,
                model,
                desktop: (!mode.floating() && !(mode.background() && safe)).then(|| {
                    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
                    let mut desktop = desktop::Desktop::new(capture);
                    #[cfg(target_os = "linux")]
                    {
                        use eframe::glow::HasContext as _;
                        desktop.slow = cc.gl.as_ref().is_some_and(|gl| {
                            // SAFETY: the context is current while the app is made.
                            let name = unsafe { gl.get_parameter_string(eframe::glow::RENDERER) };
                            video::software(&name)
                        });
                    }
                    desktop
                }),
                #[cfg(target_os = "linux")]
                visit: Default::default(),
                ui: Default::default(),
                window_picker: None,
                previews: None,
                #[cfg(target_os = "linux")]
                switcher: None,
                #[cfg(target_os = "linux")]
                window_menu: None,
                #[cfg(target_os = "linux")]
                glance_at: None,
                #[cfg(target_os = "linux")]
                keys: Default::default(),
                app_menu: None,
                #[cfg(target_os = "linux")]
                popped_up: false,
                hover: Default::default(),
                tray: Default::default(),
                tray_apps: Default::default(),
                settings: Default::default(),
                started: Instant::now(),
                frames: app::frames::Frames::new(),
                looks: looks::Follow::default(),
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
            };
            #[cfg(target_os = "linux")]
            if welcome {
                app.open_settings(&cc.egui_ctx, Some("welcome"));
            }
            #[cfg(windows)]
            if env::args().nth(1).as_deref() == Some("--settings") {
                let page = env::args().nth(2).and_then(|page| pages::known(&page));
                app.open_settings(&cc.egui_ctx, page);
            }
            #[cfg(target_os = "linux")]
            if mode == Mode::Current && session::own() && !keeper::again() {
                sounds::play(sounds::Event::Hello);
            }
            if let Some(page) = keeper::open_page().and_then(pages::known) {
                app.open_settings(&cc.egui_ctx, Some(page));
            }
            Ok(Box::new(keeper::watch::Watch::new(app)))
        }),
    )?;
    #[cfg(target_os = "linux")]
    data_used::finish();
    night_light::stop();
    drop(instance);
    // Only Windows has a process for the shortcuts alone.
    if cfg!(windows)
        && mode == Mode::Current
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

#[cfg(test)]
mod tests;

#[cfg(test)]
mod ui_tests;
