//! The running program: its parts and where its panels go on the screen.
use super::*;

mod actions;
mod background;
mod draw;
#[cfg(target_os = "linux")]
pub(crate) mod glance;
mod launch;
#[cfg(windows)]
pub(super) use launch::file_browser_command;
pub(super) use launch::{launch_files, open_entry};
mod panels;
mod sets;
#[cfg(target_os = "linux")]
mod switch;
#[cfg(target_os = "linux")]
mod window_menu;
pub(crate) type LaunchResult = Result<Option<std::process::Child>, String>;

pub(crate) struct App {
    pub(crate) replacement: replacement::Controller,
    pub(crate) win_key: Option<win_key::Listener>,
    pub(crate) bars: Option<bars::Bars>,
    pub(crate) return_focus: Option<(isize, u32)>,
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
    pub(crate) app_menu: Option<surfaces::AppMenu>,
    pub(crate) hover: hover::Hover,
    pub(crate) started: Instant,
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

fn at_the_tray(panel: Panel) -> bool {
    #[cfg(target_os = "linux")]
    return panel == Panel::Signs;
    #[cfg(not(target_os = "linux"))]
    {
        let _ = panel;
        false
    }
}

pub(super) fn layout(r: Rect, panel: Panel, left: bool) -> (Rect, Rect) {
    let bar = Rect::from_min_max(
        pos2(r.left(), (r.bottom() - bar_h()).max(r.top())),
        r.right_bottom(),
    );
    let (width, height) = match panel {
        Panel::Quick => (355f32, 580f32),
        Panel::Mixer | Panel::Network => (412., 576.),
        Panel::TrayApps => (412., 546.),
        Panel::Shortcuts => (356., 252.),
        Panel::Notifications => (366., 400.),
        Panel::Calendar => (355., 394.),
        Panel::Clipboard => (412., 546.),
        #[cfg(target_os = "linux")]
        Panel::Signs => (crate::tray::signs::WIDTH, crate::tray::signs::height()),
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
            | Panel::Clipboard
    ) || at_the_tray(panel)
    {
        r.right() - size.x - 12.
    } else if left {
        r.left() + 12.
    } else {
        (r.center().x - size.x / 2.).round()
    };
    let popup = Rect::from_min_size(pos2(x, bar.top() - 10. - size.y), size);
    (bar, popup)
}

/// The launcher. Its top stays where it is while the results change.
pub(super) fn launcher_layout(r: Rect, bar: Rect, height: f32) -> Rect {
    let room = (bar.top() - r.top()).max(0.);
    let above = (room * 0.18).round();
    let size = vec2(
        surfaces::LAUNCHER_W.min(r.width() - 24.),
        height.min(room - above - 20.).max(0.),
    );
    let left = (r.center().x - size.x / 2.).round();
    Rect::from_min_size(pos2(left, r.top() + above), size)
}
