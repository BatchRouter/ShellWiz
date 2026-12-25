//! Window list, window actions and displays through EWMH and RandR.
use super::{Bounds, Place, Window, WindowManager, nearest};
use crate::{displays::Display, layouts, native::RECT, snap, window::Op};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, OnceLock},
};
use x11rb::{
    connection::Connection,
    properties::WmSizeHints,
    protocol::{
        randr::ConnectionExt as _,
        res::{ClientIdMask, ClientIdSpec, ConnectionExt as _},
        xproto::{
            Atom, AtomEnum, ClientMessageEvent, ConfigureWindowAux, ConnectionExt as _, EventMask,
            InputFocus, PropMode, Window as XWindow,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        UTF8_STRING,
        WM_CHANGE_STATE,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_CLIENT_LIST_STACKING,
        _NET_CLOSE_WINDOW,
        _NET_CURRENT_DESKTOP,
        _NET_NUMBER_OF_DESKTOPS,
        _NET_WM_DESKTOP,
        _GTK_FRAME_EXTENTS,
        _NET_FRAME_EXTENTS,
        _NET_MOVERESIZE_WINDOW,
        _NET_WM_ICON,
        _NET_WM_NAME,
        _NET_WM_OPAQUE_REGION,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_HIDDEN,
        _NET_WM_STATE_MAXIMIZED_HORZ,
        _NET_WM_STATE_MAXIMIZED_VERT,
        _NET_WM_STATE_SKIP_TASKBAR,
        _NET_WM_STRUT,
        _NET_WM_STRUT_PARTIAL,
        _NET_WM_WINDOW_TYPE,
        _NET_WM_WINDOW_TYPE_DESKTOP,
        _NET_WM_WINDOW_TYPE_DOCK,
    }
}

/// Requests from a taskbar carry this source, so focus stealing rules allow them.
const FROM_PAGER: u32 = 2;
const ICONIC: u32 = 3;
/// A window with this workspace is on all of them.
const EVERYWHERE: u32 = u32::MAX;
const MAX_ICON_UNITS: u32 = 4 * 1024 * 1024;

type Icon = Option<Arc<eframe::egui::ColorImage>>;
/// Decoded window icons. Shared, because the connection that hears about a new
/// icon is not the one that reads it.
static ICONS: LazyLock<Mutex<HashMap<isize, Icon>>> = LazyLock::new(Mutex::default);

fn cached_icon(window: isize, read: impl FnOnce() -> Icon) -> Icon {
    if let Some(icon) = ICONS.lock().unwrap().get(&window) {
        return icon.clone();
    }
    let icon = read();
    ICONS.lock().unwrap().insert(window, icon.clone());
    icon
}

/// The next scan reads this window's icon again.
pub fn forget_icon(window: isize) {
    ICONS.lock().unwrap().remove(&window);
}

pub struct Server {
    pub connection: RustConnection,
    pub root: XWindow,
    pub atoms: Atoms,
    /// Where snapped windows were before.
    snapped: Mutex<HashMap<isize, Bounds>>,
}

fn text(error: impl std::fmt::Display) -> String {
    format!("X11: {error}")
}

/// The connection used by the taskbar window itself.
pub fn server() -> Option<&'static Server> {
    static SERVER: OnceLock<Option<Server>> = OnceLock::new();
    SERVER.get_or_init(|| Server::connect().ok()).as_ref()
}

fn host() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|name| name.trim().to_owned())
        .unwrap_or_default()
}

/// A window can claim any process ID, and an app on another computer has a
/// number that means nothing here. The X server knows who connected, so its
/// answer (`known`) counts. An old server without that answer leaves the claim.
fn local_pid(machine: &[u8], host: &[u8], known: Option<Option<u32>>, claimed: Option<u32>) -> u32 {
    let machine = machine.strip_suffix(&[0]).unwrap_or(machine);
    let here = machine == host;
    let pid = match known {
        Some(pid) if here || machine.is_empty() => pid,
        None if here => claimed,
        _ => None,
    };
    pid.unwrap_or(0)
}

impl Server {
    pub fn connect() -> Result<Self, String> {
        let (connection, screen) = x11rb::connect(None).map_err(text)?;
        let root = connection.setup().roots[screen].root;
        let atoms = Atoms::new(&connection)
            .map_err(text)?
            .reply()
            .map_err(text)?;
        Ok(Self {
            connection,
            root,
            atoms,
            snapped: Mutex::default(),
        })
    }

    pub fn numbers(&self, window: XWindow, property: Atom, limit: u32) -> Vec<u32> {
        self.connection
            .get_property(false, window, property, AtomEnum::ANY, 0, limit)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .and_then(|reply| reply.value32().map(Iterator::collect))
            .unwrap_or_default()
    }

    fn bytes(&self, window: XWindow, property: impl Into<Atom>) -> Vec<u8> {
        self.connection
            .get_property(false, window, property, AtomEnum::ANY, 0, 1024)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.value)
            .unwrap_or_default()
    }

    /// The process on this computer that opened the window, or 0.
    pub fn pid(&self, window: isize) -> u32 {
        let window = window as XWindow;
        let machine = self.bytes(window, AtomEnum::WM_CLIENT_MACHINE);
        let claimed = self.numbers(window, self.atoms._NET_WM_PID, 1);
        let asked = ClientIdSpec {
            client: window,
            mask: ClientIdMask::LOCAL_CLIENT_PID,
        };
        let known = self
            .connection
            .res_query_client_ids(&[asked])
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.ids.iter().find_map(|id| id.value.first().copied()));
        local_pid(&machine, host().as_bytes(), known, claimed.first().copied())
    }

    pub fn exists(&self, window: isize) -> bool {
        window > 0
            && self
                .connection
                .get_window_attributes(window as XWindow)
                .is_ok_and(|cookie| cookie.reply().is_ok())
    }

    /// Position on the root window and size, without a window manager frame.
    pub fn geometry(&self, window: isize) -> Option<Bounds> {
        let id = window as XWindow;
        let size = self.connection.get_geometry(id).ok()?.reply().ok()?;
        let origin = self
            .connection
            .translate_coordinates(id, self.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        let (x, y) = (i32::from(origin.dst_x), i32::from(origin.dst_y));
        Some([x, y, x + i32::from(size.width), y + i32::from(size.height)])
    }

    pub fn active(&self) -> isize {
        self.numbers(self.root, self.atoms._NET_ACTIVE_WINDOW, 1)
            .first()
            .map_or(0, |&window| window as isize)
    }

    pub fn root_number(&self, name: &str) -> Option<u32> {
        let atom = self.connection.intern_atom(false, name.as_bytes()).ok()?;
        self.numbers(self.root, atom.reply().ok()?.atom, 1)
            .first()
            .copied()
    }

    pub fn set_root_number(&self, name: &str, value: u32) {
        if let Ok(atom) = self.connection.intern_atom(false, name.as_bytes())
            && let Ok(atom) = atom.reply()
        {
            let _ = self.connection.change_property32(
                PropMode::REPLACE,
                self.root,
                atom.atom,
                AtomEnum::CARDINAL,
                &[value],
            );
            let _ = self.connection.flush();
        }
    }

    /// Places one of ShellWiz's own windows. A window that people cannot
    /// resize carries its first size as a limit, so that goes first.
    pub fn resize(&self, window: isize, [left, top, right, bottom]: Bounds) {
        let place = ConfigureWindowAux::new()
            .x(left)
            .y(top)
            .width((right - left).max(1) as u32)
            .height((bottom - top).max(1) as u32);
        let window = window as XWindow;
        let _ = WmSizeHints::new().set_normal_hints(&self.connection, window);
        let _ = self.connection.configure_window(window, &place);
        let _ = self.connection.flush();
    }

    /// Focus for ShellWiz's own windows. Docks are not activated by the
    /// window manager, so they take the keyboard directly.
    pub fn take_focus(&self, window: isize) -> bool {
        self.connection
            .set_input_focus(InputFocus::PARENT, window as XWindow, x11rb::CURRENT_TIME)
            .is_ok_and(|cookie| cookie.check().is_ok())
    }

    pub fn send(&self, window: isize, message: Atom, data: [u32; 5]) -> Result<(), String> {
        let event = ClientMessageEvent::new(32, window as XWindow, message, data);
        self.connection
            .send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_NOTIFY | EventMask::SUBSTRUCTURE_REDIRECT,
                event,
            )
            .map_err(text)?
            .check()
            .map_err(text)
    }

    fn icon(&self, window: isize) -> Icon {
        cached_icon(window, || {
            let data = self.numbers(window as XWindow, self.atoms._NET_WM_ICON, MAX_ICON_UNITS);
            decode_icon(&data).map(Arc::new)
        })
    }

    fn window(&self, id: isize) -> Option<Window> {
        let window = id as XWindow;
        let types = self.numbers(window, self.atoms._NET_WM_WINDOW_TYPE, 16);
        let states = self.numbers(window, self.atoms._NET_WM_STATE, 32);
        if types.contains(&self.atoms._NET_WM_WINDOW_TYPE_DOCK)
            || types.contains(&self.atoms._NET_WM_WINDOW_TYPE_DESKTOP)
            || states.contains(&self.atoms._NET_WM_STATE_SKIP_TASKBAR)
        {
            return None;
        }
        let mut title = self.bytes(window, self.atoms._NET_WM_NAME);
        if title.is_empty() {
            title = self.bytes(window, AtomEnum::WM_NAME);
        }
        // Two strings, the instance and then the class, each ending in zero.
        let class = self.bytes(window, AtomEnum::WM_CLASS);
        let mut names = class
            .split(|&byte| byte == 0)
            .filter(|part| !part.is_empty())
            .map(|part| String::from_utf8_lossy(part).into_owned());
        let instance = names.next().unwrap_or_default();
        let app_id = names.next().unwrap_or_else(|| instance.clone());
        let icon = self.icon(id);
        // A window that closes meanwhile answers only some of the questions.
        if !self.exists(id) {
            return None;
        }
        Some(Window {
            id,
            pid: self.pid(id),
            title: String::from_utf8_lossy(&title).into_owned(),
            app_id,
            instance,
            icon,
            minimized: states.contains(&self.atoms._NET_WM_STATE_HIDDEN),
            maximized: states.contains(&self.atoms._NET_WM_STATE_MAXIMIZED_VERT)
                && states.contains(&self.atoms._NET_WM_STATE_MAXIMIZED_HORZ),
            workspace: self
                .number(window, self.atoms._NET_WM_DESKTOP)
                .filter(|&number| number != EVERYWHERE)
                .map(|number| number as usize),
            dialog: self
                .number(window, AtomEnum::WM_TRANSIENT_FOR.into())
                .is_some_and(|owner| owner != 0 && owner != self.root),
        })
    }

    /// The window as the person sees it: with the window manager's frame and
    /// without the invisible shadow border that GTK apps add.
    fn frame(&self, id: isize) -> Option<Bounds> {
        let [left, top, right, bottom] = self.geometry(id)?;
        let (outer, shadow) = self.borders(id);
        Some([
            left - outer[0] + shadow[0],
            top - outer[2] + shadow[2],
            right + outer[1] - shadow[1],
            bottom + outer[3] - shadow[3],
        ])
    }

    /// Frame and shadow sizes: left, right, top, bottom.
    fn borders(&self, id: isize) -> ([i32; 4], [i32; 4]) {
        let read = |property| {
            <[u32; 4]>::try_from(self.numbers(id as XWindow, property, 4))
                .unwrap_or_default()
                .map(|value| value.min(1000) as i32)
        };
        (
            read(self.atoms._NET_FRAME_EXTENTS),
            read(self.atoms._GTK_FRAME_EXTENTS),
        )
    }

    fn usable(&self, screen: Bounds) -> Bounds {
        let struts: Vec<[u32; 12]> = self
            .numbers(self.root, self.atoms._NET_CLIENT_LIST, 4096)
            .into_iter()
            .filter_map(|window| {
                self.numbers(window, self.atoms._NET_WM_STRUT_PARTIAL, 12)
                    .try_into()
                    .ok()
            })
            .collect();
        let [_, _, width, height] = self.geometry(self.root as isize).unwrap_or(screen);
        without_struts(screen, (width, height), &struts)
    }

    /// Moves the visible window edges to `bounds`.
    fn place(&self, id: isize, bounds: Bounds) -> Result<(), String> {
        let [left, top, right, bottom] = bounds;
        let (outer, shadow) = self.borders(id);
        let size = |from: i32, to: i32, a: usize, b: usize| {
            (to - from - outer[a] - outer[b] + shadow[a] + shadow[b]).max(1) as u32
        };
        // x, y, width and height are all given.
        const FIELDS: u32 = 0b1111 << 8 | FROM_PAGER << 12;
        self.send(
            id,
            self.atoms._NET_MOVERESIZE_WINDOW,
            [
                FIELDS,
                (left - shadow[0]) as u32,
                (top - shadow[2]) as u32,
                size(left, right, 0, 1),
                size(top, bottom, 2, 3),
            ],
        )
    }

    fn maximize(&self, id: isize, on: bool) -> Result<(), String> {
        self.send(
            id,
            self.atoms._NET_WM_STATE,
            [
                u32::from(on),
                self.atoms._NET_WM_STATE_MAXIMIZED_VERT,
                self.atoms._NET_WM_STATE_MAXIMIZED_HORZ,
                FROM_PAGER,
                0,
            ],
        )
    }
}

impl Server {
    fn number(&self, window: XWindow, name: u32) -> Option<u32> {
        self.numbers(window, name, 1).first().copied()
    }
}

impl WindowManager for Server {
    fn stack(&self) -> Vec<isize> {
        self.numbers(self.root, self.atoms._NET_CLIENT_LIST_STACKING, 4096)
            .into_iter()
            .map(|window| window as isize)
            .collect()
    }

    fn workspaces(&self) -> (usize, usize) {
        let count = self.number(self.root, self.atoms._NET_NUMBER_OF_DESKTOPS);
        let now = self.number(self.root, self.atoms._NET_CURRENT_DESKTOP);
        (
            now.unwrap_or(0) as usize,
            count.unwrap_or(1).max(1) as usize,
        )
    }

    fn show_workspace(&self, number: usize) -> Result<(), String> {
        let root = self.root as isize;
        self.send(
            root,
            self.atoms._NET_CURRENT_DESKTOP,
            [number as u32, 0, 0, 0, 0],
        )
    }

    fn set_workspaces(&self, count: usize) -> Result<(), String> {
        let root = self.root as isize;
        self.send(
            root,
            self.atoms._NET_NUMBER_OF_DESKTOPS,
            [count as u32, 0, 0, 0, 0],
        )
    }

    fn move_to(&self, id: isize, workspace: Option<usize>) -> Result<(), String> {
        let number = workspace.map_or(EVERYWHERE, |number| number as u32);
        self.send(
            id,
            self.atoms._NET_WM_DESKTOP,
            [number, FROM_PAGER, 0, 0, 0],
        )
    }

    fn windows(&self) -> Vec<Window> {
        let ids: Vec<isize> = self
            .numbers(self.root, self.atoms._NET_CLIENT_LIST, 4096)
            .into_iter()
            .map(|window| window as isize)
            .collect();
        ICONS.lock().unwrap().retain(|id, _| ids.contains(id));
        self.snapped
            .lock()
            .unwrap()
            .retain(|id, _| ids.contains(id));
        ids.into_iter().filter_map(|id| self.window(id)).collect()
    }

    fn active(&self) -> isize {
        self.active()
    }

    fn apply(&self, op: Op, id: isize) -> Result<(), String> {
        let state = self
            .window(id)
            .ok_or("The window is no longer available.")?;
        let activate = || self.send(id, self.atoms._NET_ACTIVE_WINDOW, [FROM_PAGER, 0, 0, 0, 0]);
        match op {
            Op::Activate => activate(),
            Op::Minimize => self.send(id, self.atoms.WM_CHANGE_STATE, [ICONIC, 0, 0, 0, 0]),
            Op::Maximize => {
                self.maximize(id, true)?;
                activate()
            }
            // Like Windows, a minimized window returns to its earlier state first.
            Op::Restore if state.minimized => activate(),
            Op::Restore => self.maximize(id, false),
            Op::Close => self.send(id, self.atoms._NET_CLOSE_WINDOW, [0, FROM_PAGER, 0, 0, 0]),
            Op::End => Err("Ending an app needs confirmation.".into()),
        }
    }

    fn displays(&self) -> Result<Vec<Display>, String> {
        let monitors = self
            .connection
            .randr_get_monitors(self.root, true)
            .map_err(text)?
            .reply()
            .map_err(text)?
            .monitors;
        let dpi = (crate::native::dpi() * 96.0).round() as u32;
        let mut displays: Vec<_> = monitors
            .into_iter()
            .map(|monitor| {
                let (left, top) = (i32::from(monitor.x), i32::from(monitor.y));
                Display {
                    device: self
                        .connection
                        .get_atom_name(monitor.name)
                        .ok()
                        .and_then(|cookie| cookie.reply().ok())
                        .map(|reply| String::from_utf8_lossy(&reply.name).into_owned())
                        .unwrap_or_default(),
                    bounds: RECT {
                        left,
                        top,
                        right: left + i32::from(monitor.width),
                        bottom: top + i32::from(monitor.height),
                    },
                    primary: monitor.primary,
                    tray: 0,
                    dpi,
                }
            })
            .collect();
        // A primary display is optional in X11 and required by the taskbar.
        if !displays.iter().any(|display| display.primary)
            && let Some(first) = displays.first_mut()
        {
            first.primary = true;
        }
        Ok(displays)
    }

    fn work_area(&self) -> Bounds {
        self.displays()
            .ok()
            .and_then(|displays| displays.into_iter().find(|display| display.primary))
            .map_or([0, 0, 1280, 720], |display| {
                self.usable(edges(display.bounds))
            })
    }

    fn free_around(&self, id: isize) -> Option<Bounds> {
        let screens: Vec<_> = self
            .displays()
            .ok()?
            .into_iter()
            .map(|display| edges(display.bounds))
            .collect();
        nearest(&screens, self.frame(id)?).map(|screen| self.usable(screen))
    }

    fn place_of(&self, id: isize) -> Option<Place> {
        Some(Place {
            area: self.frame(id)?,
            maximized: self.window(id)?.maximized,
        })
    }

    fn put(&self, id: isize, place: Place) -> Result<(), String> {
        self.maximize(id, place.maximized)?;
        if place.maximized {
            return Ok(());
        }
        self.place(id, place.area)
    }

    fn snap(&self, id: isize, command: snap::Command) -> Result<(), String> {
        const GONE: &str = "The app window is no longer available for snapping.";
        let state = self.window(id).ok_or(GONE)?;
        let frame = self.frame(id).ok_or(GONE)?;
        let saved = self.snapped.lock().unwrap().get(&id).copied();
        match command {
            snap::Command::Maximize => return self.maximize(id, true),
            snap::Command::Restore if state.maximized => return self.maximize(id, false),
            snap::Command::Restore => {
                let bounds = saved.ok_or("The app window has no saved snap position.")?;
                self.snapped.lock().unwrap().remove(&id);
                return self.place(id, bounds);
            }
            _ => {}
        }
        let free = self
            .free_around(id)
            .ok_or("No display found for the app window.")?;
        let bounds = layouts::zone(command, free).ok_or("Choose a snap layout.")?;
        if saved.is_none() && !state.maximized {
            self.snapped.lock().unwrap().insert(id, frame);
        }
        self.maximize(id, false)?;
        self.place(id, bounds)
    }
}

fn edges(r: RECT) -> Bounds {
    [r.left, r.top, r.right, r.bottom]
}

/// A screen without the panels that reserve space on it. Struts are measured
/// from the edges of the whole desktop and have a start and end along it.
fn without_struts(screen: Bounds, desktop: (i32, i32), struts: &[[u32; 12]]) -> Bounds {
    let [mut left, mut top, mut right, mut bottom] = screen;
    for strut in struts {
        let s = strut.map(|value| i32::try_from(value).unwrap_or(i32::MAX / 2));
        let along = |from: i32, to: i32, start: usize| from <= s[start + 1] && to > s[start];
        let vertical = |start| along(screen[1], screen[3], start);
        let horizontal = |start| along(screen[0], screen[2], start);
        // A panel deeper than half the screen belongs to a neighbouring one.
        let limit = |edge: i32, current: i32, size: i32| (edge - current).abs() <= size / 2;
        let (width, height) = (screen[2] - screen[0], screen[3] - screen[1]);
        if s[0] > left && vertical(4) && limit(s[0], screen[0], width) {
            left = s[0];
        }
        if s[1] > 0
            && desktop.0 - s[1] < right
            && vertical(6)
            && limit(desktop.0 - s[1], screen[2], width)
        {
            right = desktop.0 - s[1];
        }
        if s[2] > top && horizontal(8) && limit(s[2], screen[1], height) {
            top = s[2];
        }
        if s[3] > 0
            && desktop.1 - s[3] < bottom
            && horizontal(10)
            && limit(desktop.1 - s[3], screen[3], height)
        {
            bottom = desktop.1 - s[3];
        }
    }
    [left, top, right, bottom]
}

/// `_NET_WM_ICON` holds several images, each as width, height and ARGB pixels.
/// Picks the smallest one that still fills a taskbar button at high scale.
fn decode_icon(units: &[u32]) -> Option<eframe::egui::ColorImage> {
    let mut rest = units;
    let mut best: Option<(usize, usize, &[u32])> = None;
    while let [width, height, tail @ ..] = rest {
        let (width, height) = (*width as usize, *height as usize);
        let length = width.checked_mul(height)?;
        if length == 0 || length > tail.len() {
            break;
        }
        let edge = width.min(height);
        let better = best.is_none_or(|(w, h, _)| {
            let old = w.min(h);
            if old < 64 {
                edge > old
            } else {
                edge >= 64 && edge < old
            }
        });
        if better {
            best = Some((width, height, &tail[..length]));
        }
        rest = &tail[length..];
    }
    let (width, height, pixels) = best?;
    let rgba = pixels
        .iter()
        .flat_map(|pixel| {
            let [a, r, g, b] = pixel.to_be_bytes();
            eframe::egui::Color32::from_rgba_unmultiplied(r, g, b, a).to_array()
        })
        .collect();
    crate::window::icon_texture(rgba, [width, height])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_id_comes_from_this_computer_and_the_x_server() {
        let known = Some(Some(7));
        assert_eq!(local_pid(b"here", b"here", known, Some(9)), 7);
        assert_eq!(local_pid(b"here\0", b"here", known, Some(9)), 7);
        assert_eq!(local_pid(b"", b"here", known, Some(9)), 7);
        assert_eq!(local_pid(b"there", b"here", known, Some(9)), 0);
        assert_eq!(local_pid(b"here", b"here", Some(None), Some(9)), 0);
        // Without an answer from the server.
        assert_eq!(local_pid(b"here", b"here", None, Some(9)), 9);
        assert_eq!(local_pid(b"there", b"here", None, Some(9)), 0);
        assert_eq!(local_pid(b"", b"here", None, Some(9)), 0);
    }

    /// `xvfb-run -a cargo test the_x_server_names -- --ignored`
    #[test]
    #[ignore = "opens a window on the X server in DISPLAY"]
    fn the_x_server_names_the_process_of_a_window() {
        let server = Server::connect().unwrap();
        let window = server.connection.generate_id().unwrap();
        server
            .connection
            .create_window(
                0,
                window,
                server.root,
                0,
                0,
                9,
                9,
                0,
                x11rb::protocol::xproto::WindowClass::INPUT_OUTPUT,
                0,
                &Default::default(),
            )
            .unwrap();
        let claim = |machine: &str| {
            let connection = &server.connection;
            let (pid, kind) = (server.atoms._NET_WM_PID, AtomEnum::CARDINAL);
            connection
                .change_property32(PropMode::REPLACE, window, pid, kind, &[1234])
                .unwrap();
            let (name, kind) = (AtomEnum::WM_CLIENT_MACHINE, AtomEnum::STRING);
            connection
                .change_property8(PropMode::REPLACE, window, name, kind, machine.as_bytes())
                .unwrap();
        };
        claim(&host());
        assert_eq!(server.pid(window as isize), std::process::id());
        claim("another-computer.example");
        assert_eq!(server.pid(window as isize), 0);
    }

    #[test]
    fn work_area_leaves_out_only_the_panels_on_that_screen() {
        // Two screens side by side, the right one shorter.
        let (left, right) = ([0, 0, 1920, 1080], [1920, 0, 3200, 720]);
        let desktop = (3200, 1080);
        let bar = |from: u32, to: u32, depth: u32| {
            let mut strut = [0; 12];
            strut[3] = depth;
            strut[10] = from;
            strut[11] = to;
            strut
        };
        // The right bar's strut also counts the dead space below its screen.
        let struts = [bar(0, 1919, 48), bar(1920, 3199, 360 + 48)];
        assert_eq!(without_struts(left, desktop, &struts), [0, 0, 1920, 1032]);
        assert_eq!(
            without_struts(right, desktop, &struts),
            [1920, 0, 3200, 672]
        );
        let mut top = [0; 12];
        top[2] = 30;
        top[9] = 1919;
        assert_eq!(without_struts(left, desktop, &[top]), [0, 30, 1920, 1080]);
        assert_eq!(without_struts(right, desktop, &[top]), right);
        assert_eq!(nearest(&[left, right], [2000, 100, 2400, 300]), Some(right));
        assert_eq!(nearest(&[left, right], [-900, 0, -500, 90]), Some(left));
    }

    #[test]
    fn a_changed_icon_is_read_again() {
        let window = -1;
        let icon = || Some(Arc::new(eframe::egui::ColorImage::default()));
        assert!(cached_icon(window, || None).is_none());
        assert!(cached_icon(window, icon).is_none());
        forget_icon(window);
        assert!(cached_icon(window, icon).is_some());
        forget_icon(window);
    }

    #[test]
    fn icon_prefers_the_smallest_sharp_image_and_ignores_truncated_data() {
        let image = |edge: u32, color: u32| {
            let mut units = vec![edge, edge];
            units.extend(std::iter::repeat_n(color, (edge * edge) as usize));
            units
        };
        let mut data = image(16, 0xffff0000);
        data.extend(image(128, 0xff00ff00));
        data.extend(image(64, 0xff0000ff));
        data.extend([256, 256, 0xffffffff]);
        let icon = decode_icon(&data).unwrap();
        assert_eq!(icon.size, [64, 64]);
        assert_eq!(icon.pixels[0], eframe::egui::Color32::from_rgb(0, 0, 255));
        assert!(decode_icon(&[]).is_none());
        assert!(decode_icon(&[8, 8, 1]).is_none());
    }
}
