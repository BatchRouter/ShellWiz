//! The taskbar window on Linux.
use crate::{Panel, wm};
use eframe::egui;
pub use shellwiz::native::{hwnd, init_dpi};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicI32, Ordering},
    },
};
use wm::x11;
use x11rb::{
    connection::Connection,
    protocol::{
        shape::{self, ConnectionExt as _},
        xproto::{
            AtomEnum, ChangeWindowAttributesAux, ClipOrdering, ConfigureWindowAux,
            ConnectionExt as _, PropMode, Rectangle, StackMode, Window as XWindow,
        },
    },
    wrapper::ConnectionExt as _,
};

#[path = "covered.rs"]
mod covered;

/// Requests in the order they came, so that quick ones do not replace each other.
static PENDING: Mutex<VecDeque<i32>> = Mutex::new(VecDeque::new());

/// Physical pixels on the whole desktop. Shared screens use the Windows name.
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

pub struct Disk {
    pub name: String,
    pub path: PathBuf,
    pub free: u64,
    pub total: u64,
}

/// The root filesystem and other real disks, in mount order.
pub fn disks() -> Vec<Disk> {
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let mut devices = Vec::new();
    let mut disks = Vec::new();
    for line in mounts.lines() {
        let mut fields = line.split(' ');
        let (Some(device), Some(path)) = (fields.next(), fields.next()) else {
            continue;
        };
        // Network shares can block and loop devices are app images.
        if !device.starts_with("/dev/")
            || device.starts_with("/dev/loop")
            || path.starts_with("/boot")
            || devices.contains(&device)
        {
            continue;
        }
        devices.push(device);
        let path = PathBuf::from(path.replace("\\040", " "));
        if let Some((free, total)) = space(&path) {
            let name = if path == std::path::Path::new("/") {
                "System".into()
            } else {
                path.file_name()
                    .map_or_else(|| "/".into(), |name| name.to_string_lossy().into_owned())
            };
            disks.push(Disk {
                name,
                path,
                free,
                total,
            });
        }
    }
    disks.sort_by_key(|disk| disk.path.as_os_str() != "/");
    disks
}

fn space(path: &std::path::Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    let mut info: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(path.as_ptr(), &mut info) } != 0 || info.f_blocks == 0 {
        return None;
    }
    let block = info.f_frsize as u64;
    Some((info.f_bavail as u64 * block, info.f_blocks as u64 * block))
}

/// The desktop scale before a window exists.
pub fn dpi() -> f32 {
    x11::server()
        .and_then(|server| {
            x11rb::resource_manager::new_from_default(&server.connection)
                .ok()?
                .get_value::<f32>("Xft.dpi", "")
                .ok()?
        })
        .filter(|dpi| (48.0..=960.0).contains(dpi))
        .map_or(1.0, |dpi| dpi / 96.0)
}

pub fn primary() -> RECT {
    crate::displays::all()
        .ok()
        .and_then(|displays| displays.into_iter().find(|display| display.primary))
        .map_or(
            RECT {
                left: 0,
                top: 0,
                right: 1280,
                bottom: 720,
            },
            |display| display.bounds,
        )
}

pub fn virtual_screen() -> RECT {
    let displays = crate::displays::all().unwrap_or_default();
    displays
        .into_iter()
        .map(|display| display.bounds)
        .reduce(|a, b| RECT {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        })
        .unwrap_or_else(primary)
}

pub fn work() -> RECT {
    let [left, top, right, bottom] = wm::get().work_area();
    RECT {
        left,
        top,
        right,
        bottom,
    }
}

pub fn owner(window: isize) -> u32 {
    x11::server().map_or(0, |server| server.pid(window))
}

pub fn alive(window: isize, pid: u32) -> bool {
    x11::server().is_some_and(|server| server.exists(window) && server.pid(window) == pid)
}

/// A request from another process, using the same numbers as on Windows.
pub fn request(code: i32) {
    const MOST: usize = 16;
    let mut pending = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
    if pending.len() < MOST {
        pending.push_back(code);
    }
}

static CONTEXT: std::sync::OnceLock<egui::Context> = std::sync::OnceLock::new();

/// Lets shortcut and command threads wake the taskbar.
pub fn wake_with(ctx: &egui::Context) {
    let _ = CONTEXT.set(ctx.clone());
}

pub fn wake() {
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

pub fn toggle_requested() -> i32 {
    let mut pending = PENDING.lock().unwrap_or_else(PoisonError::into_inner);
    let next = pending.pop_front().unwrap_or(0);
    if !pending.is_empty() {
        wake();
    }
    next
}

pub fn win_start_requested() -> bool {
    false
}

/// Passes a request to the taskbar process from another ShellWiz window.
pub fn notify(_taskbar: isize, code: usize) {
    crate::current::forward(code);
}

/// The desktop settings travel to the wallpaper process in a root property.
const LOOK: &str = "_SHELLWIZ_DESKTOP";

pub fn set_desktop_look(look: usize) {
    static LAST: AtomicI32 = AtomicI32::new(0);
    if LAST.swap(look as i32, Ordering::Relaxed) != look as i32
        && let Some(server) = x11::server()
    {
        server.set_root_number(LOOK, look as u32);
    }
}

pub fn desktop_look() -> Option<usize> {
    x11::server()?
        .root_number(LOOK)
        .map(|look| look as usize)
        .filter(|look| look & 0x100 != 0)
}

/// Draws the desktop again as soon as its settings change.
pub fn follow_desktop_look(ctx: &eframe::egui::Context) {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut last = desktop_look();
            loop {
                std::thread::sleep(std::time::Duration::from_millis(250));
                let look = desktop_look();
                if look != last {
                    last = look;
                    ctx.request_repaint();
                }
            }
        });
    });
}

pub fn focus(window: isize) -> bool {
    let Some(server) = x11::server() else {
        return false;
    };
    if server.pid(window) == std::process::id() {
        server.take_focus(window)
    } else {
        wm::get().apply(crate::window::Op::Activate, window).is_ok()
    }
}

/// A window that belongs to ShellWiz's taskbar.
pub fn shared_bar(window: isize) -> bool {
    window != 0 && owner(window) == std::process::id()
}

pub fn dim(window: isize) -> (i32, i32) {
    x11::server()
        .and_then(|server| server.geometry(window))
        .map_or((0, 0), |[left, top, right, bottom]| {
            (right - left, bottom - top)
        })
}

pub fn tooltip_bounds(ctx: &egui::Context) -> Option<egui::Rect> {
    // Layer visibility includes the preceding frame. Keep the region only
    // while a tooltip was actually drawn during this pass.
    if egui::Tooltip::seconds_since_last_tooltip(ctx) > 0. {
        return None;
    }
    ctx.memory(|m| {
        m.layer_ids()
            .filter(|layer| layer.order == egui::Order::Tooltip && m.areas().is_visible(layer))
            .filter_map(|layer| m.area_rect(layer.id))
            .filter(|r| r.is_finite() && r.is_positive())
            .last()
    })
}

/// Keeps other windows off the bar. False when the desktop refused it.
fn reserve(server: &x11::Server, window: XWindow, screen: RECT, bar: i32) -> bool {
    // Struts are measured from the edge of the whole X screen.
    let bottom = virtual_screen().bottom;
    let depth = (bottom - screen.bottom + bar).max(0) as u32;
    let (first, last) = (screen.left as u32, screen.right as u32 - 1);
    let strut = [0, 0, 0, depth, 0, 0, 0, 0, 0, 0, first, last];
    [
        (server.atoms._NET_WM_STRUT_PARTIAL, &strut[..]),
        (server.atoms._NET_WM_STRUT, &strut[..4]),
    ]
    .into_iter()
    .all(|(property, value)| {
        server
            .connection
            .change_property32(
                PropMode::REPLACE,
                window,
                property,
                AtomEnum::CARDINAL,
                value,
            )
            .is_ok_and(|cookie| cookie.check().is_ok())
    })
}

pub struct Host {
    pub handle: isize,
    display: Option<crate::displays::Display>,
    pub hotkey: &'static str,
    pub reserved: bool,
    pub session: bool,
    floating: bool,
    scale: f32,
    last_shape: Option<Vec<[i32; 4]>>,
    opaque: [u32; 4],
    room: f32,
    /// The height of the bar and whether its room is free, as last placed.
    bar: (f32, Option<bool>),
}

impl Host {
    pub fn new(
        handle: isize,
        floating: bool,
        session: bool,
        _background: bool,
        _bind: bool,
        _shared: bool,
        display: Option<crate::displays::Display>,
    ) -> Self {
        let scale = display
            .as_ref()
            .map_or_else(dpi, |display| display.dpi as f32 / 96.);
        let mut host = Self {
            handle,
            scale,
            display,
            hotkey: "",
            reserved: false,
            session,
            floating,
            last_shape: None,
            opaque: [0; 4],
            room: crate::PANEL_ROOM,
            bar: (crate::bar_h(), None),
        };
        host.clear_background();
        host.reposition();
        host
    }

    /// A part of the window that was hidden until now shows nothing before the
    /// next picture. Without this, old contents of the memory flash up.
    fn clear_background(&self) {
        if let Some(server) = x11::server().filter(|_| self.floating) {
            let clear = ChangeWindowAttributesAux::new().background_pixel(0);
            let window = self.handle as XWindow;
            let _ = server.connection.change_window_attributes(window, &clear);
            let _ = server.connection.flush();
        }
    }

    pub fn check(&mut self, _bar: bool, _background: bool) {}

    fn screen(&self) -> RECT {
        self.display
            .as_ref()
            .map_or_else(primary, |display| display.bounds)
    }

    /// Follows the screen. The window library or the window manager can put an
    /// old size back, so this compares with where the window really is.
    pub fn set_display(&mut self, display: crate::displays::Display) {
        let changed = self
            .display
            .as_ref()
            .is_none_or(|old| old.bounds != display.bounds);
        self.display = Some(display);
        let moved = self.floating
            && x11::server().is_some_and(|server| {
                server
                    .geometry(self.handle)
                    .is_some_and(|bounds| bounds != self.place())
            });
        if changed || moved {
            self.reposition();
        }
    }

    /// The bar and the room above it for open panels.
    fn place(&self) -> [i32; 4] {
        let screen = self.screen();
        let height = (((self.room + crate::bar_h()) * self.scale).round() as i32)
            .min(screen.bottom - screen.top);
        [
            screen.left,
            screen.bottom - height,
            screen.right,
            screen.bottom,
        ]
    }

    /// How much room panels need above the bar. The launcher needs all of it.
    pub fn make_room(&mut self, room: f32) {
        if self.room != room {
            self.room = room;
            self.reposition();
        }
    }

    /// Panels stay visible. The window manager covers them for fullscreen apps.
    pub fn conceal(&mut self, _hidden: bool) {}

    pub fn placed(&self) -> bool {
        self.last_shape.is_some()
    }

    /// The mouse position in this window, even between egui's own events.
    pub fn pointer(&self, scale: f32) -> Option<egui::Pos2> {
        let server = x11::server()?;
        let reply = server
            .connection
            .query_pointer(self.handle as XWindow)
            .ok()?
            .reply()
            .ok()?;
        let (x, y) = (i32::from(reply.win_x), i32::from(reply.win_y));
        self.last_shape
            .as_ref()?
            .iter()
            .any(|&[left, top, right, bottom]| {
                (left..right).contains(&x) && (top..bottom).contains(&y)
            })
            .then(|| egui::pos2(x as f32 / scale, y as f32 / scale))
    }

    pub fn raise_without_focus(&self) {
        if let Some(server) = x11::server() {
            let raise = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
            let _ = server
                .connection
                .configure_window(self.handle as XWindow, &raise);
            let _ = server.connection.flush();
        }
    }

    /// The desktop's own icons are in a window like this one. It has to stay
    /// below, also when it is made again for a new display.
    pub fn cover_other_desktops(&mut self) {
        let Some(server) = x11::server() else { return };
        let top = server
            .numbers(server.root, server.atoms._NET_CLIENT_LIST_STACKING, 4096)
            .into_iter()
            .rfind(|&window| {
                server
                    .numbers(window, server.atoms._NET_WM_WINDOW_TYPE, 16)
                    .contains(&server.atoms._NET_WM_WINDOW_TYPE_DESKTOP)
            });
        if top.is_some_and(|top| top as isize != self.handle) {
            self.raise_without_focus();
        }
        // Nothing shows through now, so the window manager can skip the rest.
        let size = virtual_screen();
        let opaque = [
            0,
            0,
            (size.right - size.left) as u32,
            (size.bottom - size.top) as u32,
        ];
        if self.opaque != opaque {
            self.opaque = opaque;
            let _ = server.connection.change_property32(
                PropMode::REPLACE,
                self.handle as XWindow,
                server.atoms._NET_WM_OPAQUE_REGION,
                AtomEnum::CARDINAL,
                &opaque,
            );
            let _ = server.connection.flush();
        }
    }

    /// The wallpaper window follows every change to the screens.
    pub fn cover_desktop(&mut self) {
        let screen = virtual_screen();
        let [left, top, right, bottom] = [screen.left, screen.top, screen.right, screen.bottom];
        if let Some(server) = x11::server()
            && server.geometry(self.handle) != Some([left, top, right, bottom])
        {
            server.resize(self.handle, [left, top, right, bottom]);
        }
    }

    /// Fills the display's width at the bottom edge and reserves the bar's
    /// height there. The window itself is taller, to hold open panels.
    fn reposition(&mut self) {
        let Some(server) = x11::server().filter(|_| self.floating && self.handle != 0) else {
            return;
        };
        let scale = self.scale;
        let screen = self.screen();
        let bar = (crate::bar_h() * scale).round() as i32;
        let window = self.handle as XWindow;
        server.resize(self.handle, self.place());
        // Nothing is known about hiding before the bar was drawn once.
        if let Some(frees) = self.bar.1 {
            covered::watch(frees.then(|| {
                let place = [
                    screen.left,
                    screen.bottom - bar,
                    screen.right,
                    screen.bottom,
                ];
                (
                    [screen.left, screen.top, screen.right, screen.bottom],
                    place,
                )
            }));
            self.reserved = !frees && reserve(server, window, screen, bar);
            if frees {
                for property in [
                    server.atoms._NET_WM_STRUT_PARTIAL,
                    server.atoms._NET_WM_STRUT,
                ] {
                    let _ = server.connection.delete_property(window, property);
                }
                let _ = server.connection.flush();
            }
        }
        self.last_shape = None;
    }

    pub fn yield_to_app(&mut self, _panel: Panel, _active: Option<isize>, _px: f32) {}

    /// Clicks outside the bar and its open panel go to the windows below.
    pub fn shape(
        &mut self,
        panel: Panel,
        popup: egui::Rect,
        px: f32,
        extra: impl IntoIterator<Item = egui::Rect>,
    ) {
        let Some(server) = x11::server() else {
            return;
        };
        // The scale is a guess until egui has drawn a frame.
        let now = (crate::bar_h(), crate::bar_hide::frees_space());
        if (self.scale - px).abs() > 0.01 || self.bar != now {
            (self.scale, self.bar) = (px, now);
            self.reposition();
        }
        let (width, height) = dim(self.handle);
        if width < 1 || height < 1 {
            return;
        }
        let rectangle = |r: egui::Rect| {
            let r = (r * px).intersect(egui::Rect::from_min_max(
                egui::Pos2::ZERO,
                egui::pos2(width as f32, height as f32),
            ));
            [
                r.left().floor() as i32,
                r.top().floor() as i32,
                r.right().ceil() as i32,
                r.bottom().ceil() as i32,
            ]
        };
        // Only the edge of a hidden bar takes the pointer and can be seen.
        let bar = (crate::bar_hide::visible() * px).round().min(height as f32);
        let mut shape = vec![rectangle(
            egui::Rect::from_min_max(
                egui::pos2(0., height as f32 - bar),
                egui::pos2(width as f32, height as f32),
            ) / px,
        )];
        if panel != Panel::Closed {
            shape.push(rectangle(popup));
        }
        shape.extend(extra.into_iter().map(rectangle));
        if self.last_shape.as_ref() == Some(&shape) {
            return;
        }
        let rectangles: Vec<_> = shape
            .iter()
            .map(|&[left, top, right, bottom]| Rectangle {
                x: left as i16,
                y: top as i16,
                width: (right - left).max(0) as u16,
                height: (bottom - top).max(0) as u16,
            })
            .collect();
        // Cutting the empty part off, as on Windows, also works on desktops
        // that cannot blend windows.
        for kind in [shape::SK::INPUT, shape::SK::BOUNDING] {
            let _ = server.connection.shape_rectangles(
                shape::SO::SET,
                kind,
                ClipOrdering::UNSORTED,
                self.handle as XWindow,
                0,
                0,
                &rectangles,
            );
        }
        if server.connection.flush().is_ok() {
            self.last_shape = Some(shape);
        }
    }
}
