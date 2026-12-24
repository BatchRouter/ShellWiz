//! Window list, window actions and displays through EWMH and RandR.
use super::{Bounds, Window, WindowManager};
use crate::{displays::Display, native::RECT, window::Op};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock},
};
use x11rb::{
    connection::Connection,
    protocol::{
        randr::ConnectionExt as _,
        xproto::{
            Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, InputFocus,
            Window as XWindow,
        },
    },
    rust_connection::RustConnection,
};

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        UTF8_STRING,
        WM_CHANGE_STATE,
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_CLOSE_WINDOW,
        _NET_CURRENT_DESKTOP,
        _NET_FRAME_EXTENTS,
        _NET_MOVERESIZE_WINDOW,
        _NET_WM_ICON,
        _NET_WM_NAME,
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
        _NET_WORKAREA,
    }
}

/// Requests from a taskbar carry this source, so focus stealing rules allow them.
const FROM_PAGER: u32 = 2;
const ICONIC: u32 = 3;
const MAX_ICON_UNITS: u32 = 4 * 1024 * 1024;

pub struct Server {
    pub connection: RustConnection,
    pub root: XWindow,
    pub atoms: Atoms,
    icons: Mutex<HashMap<isize, Option<Arc<eframe::egui::ColorImage>>>>,
}

fn text(error: impl std::fmt::Display) -> String {
    format!("X11: {error}")
}

/// The connection used by the taskbar window itself.
pub fn server() -> Option<&'static Server> {
    static SERVER: OnceLock<Option<Server>> = OnceLock::new();
    SERVER.get_or_init(|| Server::connect().ok()).as_ref()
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
            icons: Mutex::default(),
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

    pub fn pid(&self, window: isize) -> u32 {
        self.numbers(window as XWindow, self.atoms._NET_WM_PID, 1)
            .first()
            .copied()
            .unwrap_or(0)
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

    fn icon(&self, window: isize) -> Option<Arc<eframe::egui::ColorImage>> {
        if let Some(icon) = self.icons.lock().unwrap().get(&window) {
            return icon.clone();
        }
        let icon =
            decode_icon(&self.numbers(window as XWindow, self.atoms._NET_WM_ICON, MAX_ICON_UNITS))
                .map(Arc::new);
        self.icons.lock().unwrap().insert(window, icon.clone());
        icon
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
        let app_id = class
            .split(|&byte| byte == 0)
            .rfind(|part| !part.is_empty())
            .map(|part| String::from_utf8_lossy(part).into_owned())
            .unwrap_or_default();
        Some(Window {
            id,
            pid: self.pid(id),
            title: String::from_utf8_lossy(&title).into_owned(),
            app_id,
            icon: self.icon(id),
            minimized: states.contains(&self.atoms._NET_WM_STATE_HIDDEN),
            maximized: states.contains(&self.atoms._NET_WM_STATE_MAXIMIZED_VERT)
                && states.contains(&self.atoms._NET_WM_STATE_MAXIMIZED_HORZ),
        })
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

impl WindowManager for Server {
    fn windows(&self) -> Vec<Window> {
        let ids: Vec<isize> = self
            .numbers(self.root, self.atoms._NET_CLIENT_LIST, 4096)
            .into_iter()
            .map(|window| window as isize)
            .collect();
        self.icons.lock().unwrap().retain(|id, _| ids.contains(id));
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
        let desktop = self
            .numbers(self.root, self.atoms._NET_CURRENT_DESKTOP, 1)
            .first()
            .copied()
            .unwrap_or(0) as usize;
        let areas = self.numbers(self.root, self.atoms._NET_WORKAREA, 256);
        let display = self
            .displays()
            .ok()
            .and_then(|displays| displays.into_iter().find(|display| display.primary))
            .map_or([0, 0, 1280, 720], |display| {
                let b = display.bounds;
                [b.left, b.top, b.right, b.bottom]
            });
        let Some(&[x, y, width, height]) = areas
            .as_chunks::<4>()
            .0
            .get(desktop)
            .or_else(|| areas.as_chunks::<4>().0.first())
        else {
            return display;
        };
        // The work area spans every display. Keep the part on the primary one.
        let area = [x, y, x + width, y + height].map(|edge| edge as i32);
        [
            area[0].max(display[0]),
            area[1].max(display[1]),
            area[2].min(display[2]),
            area[3].min(display[3]),
        ]
    }

    fn place(&self, id: isize, bounds: Bounds) -> Result<(), String> {
        self.maximize(id, false)?;
        let [left, top, right, bottom] = bounds;
        let frame = self.numbers(id as XWindow, self.atoms._NET_FRAME_EXTENTS, 4);
        let [l, r, t, b] = frame.try_into().unwrap_or([0; 4]);
        const FIELDS: u32 = 0b1111 << 8 | FROM_PAGER << 12;
        self.send(
            id,
            self.atoms._NET_MOVERESIZE_WINDOW,
            [
                FIELDS,
                left as u32,
                top as u32,
                (right - left).max(1) as u32 - (l + r).min((right - left).max(1) as u32 - 1),
                (bottom - top).max(1) as u32 - (t + b).min((bottom - top).max(1) as u32 - 1),
            ],
        )
    }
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
