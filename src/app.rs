//! The running program: its parts and where its panels go on the screen.
use super::*;
use crate::bar_edge::Dock;
use eframe::egui::Align;

mod actions;
mod background;
#[cfg(target_os = "linux")]
pub mod desktop_keys;
mod draw;
pub(crate) mod frames;
#[cfg(target_os = "linux")]
pub(crate) mod glance;
mod launch;
#[cfg(windows)]
pub(super) use launch::file_browser_command;
pub(super) use launch::{launch_files, open_entry};
mod panels;
#[cfg(target_os = "linux")]
mod screen_keys;
mod sets;
#[cfg(target_os = "linux")]
mod switch;
#[cfg(target_os = "linux")]
mod window_menu;
pub(crate) type LaunchResult = Result<Option<std::process::Child>, String>;

pub(crate) struct App {
    #[cfg(windows)]
    pub(crate) styling: Option<crate::chrome::Styling>,
    pub(crate) replacement: replacement::Controller,
    pub(crate) win_key: Option<win_key::Listener>,
    pub(crate) bars: Option<bars::Bars>,
    pub(crate) return_focus: Option<(isize, u32)>,
    /// The control of the taskbar that had the keyboard before a panel opened.
    pub(crate) opener: Option<egui::Id>,
    /// The panel that was opened with a key takes the keyboard.
    pub(crate) enter_panel: bool,
    pub(crate) bindings: Option<bindings::Runtime>,
    pub(crate) current: current::Desktop,
    pub(crate) snap: snap::Snap,
    /// The windows that were put beside each other.
    pub(crate) tiled: Option<tile::Tiled>,
    pub(crate) waiting: window_sets::Waiting,
    pub(crate) launch_tx: std::sync::mpsc::Sender<(u64, LaunchResult)>,
    pub(crate) launch_rx: std::sync::mpsc::Receiver<(u64, LaunchResult)>,
    pub(crate) action_serial: u64,
    pub(crate) tray: tray::Tray,
    pub(crate) tray_apps: tray_apps::Flyout,
    pub(crate) settings: settings::Center,
    pub(crate) host: native::Host,
    pub(crate) mode: Mode,
    pub(crate) model: Model,
    pub(crate) desktop: Option<desktop::Desktop>,
    #[cfg(target_os = "linux")]
    pub(crate) visit: desktop_keys::Visit,
    pub(crate) ui: surfaces::Surfaces,
    pub(crate) window_picker: Option<surfaces::WindowPicker>,
    pub(crate) previews: Option<surfaces::Previews>,
    #[cfg(target_os = "linux")]
    pub(crate) switcher: Option<surfaces::switcher::Switcher>,
    #[cfg(target_os = "linux")]
    pub(crate) window_menu: Option<surfaces::window_menu::WindowMenu>,
    /// Where the small bar is that says what a key changed.
    #[cfg(target_os = "linux")]
    pub(crate) glance_at: Option<Rect>,
    #[cfg(target_os = "linux")]
    pub(crate) keys: screen_keys::KeysWindow,
    pub(crate) app_menu: Option<surfaces::AppMenu>,
    /// Whether notifications popped up in the last frame.
    #[cfg(target_os = "linux")]
    pub(crate) popped_up: bool,
    pub(crate) hover: hover::Hover,
    pub(crate) started: Instant,
    pub(crate) frames: frames::Frames,
    pub(crate) looks: crate::looks::Follow,
    pub(crate) ready: bool,
    pub(crate) backdrop_pid: u32,
    pub(crate) backdrop: isize,
    pub(crate) opened: Instant,
    pub(crate) unfocused_start: Option<isize>,
    pub(crate) show_desktop: show_desktop::ShowDesktop,
    pub(crate) verify: bool,
    pub(crate) capture: bool,
    pub(crate) check: verify::Probe,
    pub(crate) last_wallpaper: Option<usize>,
}

pub(crate) fn region(ui: &mut Ui, r: Rect, name: &str) -> Ui {
    let mut child = ui.new_child(
        UiBuilder::new()
            .id_salt(name)
            .max_rect(r)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    child.set_clip_rect(r.intersect(ui.clip_rect()));
    child
}

/// Panels in the corner where the tray is.
fn at_the_tray(panel: Panel) -> bool {
    #[cfg(target_os = "linux")]
    return matches!(panel, Panel::Signs | Panel::Emoji);
    #[cfg(not(target_os = "linux"))]
    {
        let _ = panel;
        false
    }
}

/// Where a panel is that opens from `bar`.
pub(super) fn layout(r: Rect, bar: Rect, dock: Dock, panel: Panel, left: bool) -> Rect {
    let (width, height) = match panel {
        Panel::Quick => (355f32, 580f32),
        Panel::Mixer | Panel::Network => (412., 576.),
        Panel::TrayApps => (412., 546.),
        Panel::Shortcuts => (356., 252.),
        Panel::Notifications => (366., 400.),
        Panel::Calendar => (355., 394.),
        Panel::Clipboard => (412., 546.),
        #[cfg(target_os = "linux")]
        Panel::Emoji => (412., 546.),
        #[cfg(target_os = "linux")]
        Panel::Signs => (crate::tray::signs::WIDTH, crate::tray::signs::height()),
        Panel::Confirm => (MENU_W, 337.),
        Panel::Settings => (744., 532.),
        #[cfg(not(windows))]
        Panel::Snap => snap_picker::SIZE,
        _ => (MENU_W, MENU_H),
    };
    let align = if matches!(
        panel,
        Panel::Calendar
            | Panel::Quick
            | Panel::Shortcuts
            | Panel::TrayApps
            | Panel::Notifications
            | Panel::Mixer
            | Panel::Network
            | Panel::Clipboard
    ) || at_the_tray(panel)
    {
        Align::Max
    } else if left {
        Align::Min
    } else {
        Align::Center
    };
    dock.panel(r, bar, vec2(width, height), align)
}

/// The launcher. Its top stays where it is while the results change.
pub(super) fn launcher_layout(r: Rect, bar: Rect, dock: Dock, height: f32) -> Rect {
    let free = dock.room(r, bar, 0.0);
    let above = (free.height() * 0.18).round();
    let size = vec2(
        surfaces::LAUNCHER_W.min(free.width() - 24.),
        height.min(free.height() - above - 20.).max(0.),
    );
    let left = (free.center().x - size.x / 2.).round();
    Rect::from_min_size(pos2(left, free.top() + above), size)
}
