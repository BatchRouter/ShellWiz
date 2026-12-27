//! Where pictures come from: the X server, or our own window manager. The
//! clipboard is here too, because a picture has to stay after our windows close.

use super::{choose::Area, picture::Picture};
use crate::{
    window::Op,
    wm::{self, WindowManager, ours, x11},
};
use eframe::egui;
use std::{thread, time::Duration};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::{Connection, RequestConnection},
    protocol::{
        Event,
        xproto::{
            AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConnectionExt as _,
            CreateWindowAux, EventMask, ImageFormat, MOTION_NOTIFY_EVENT, PropMode,
            SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, SelectionRequestEvent, WindowClass,
        },
        xtest::ConnectionExt as _,
    },
    wrapper::ConnectionExt as _,
};
use zbus::blocking::{Connection as Bus, Proxy};

/// Pictures that are kept on the screen. They are left out of new ones.
pub const KEPT: &str = "wiz-kept-picture";
pub const IMAGE: &str = "image/png";
pub const TEXT: &str = "UTF8_STRING";
pub const LOCKED: &str = "No pictures are taken while the screen is locked.";
const NO_PICTURE: &str = "No picture of the screen could be taken.";

/// The screen as it stood, and what was where.
pub struct Scene {
    pub picture: Picture,
    /// The same with the pointer in it.
    pub pointed: Picture,
    /// From the one on top, in pixels of the picture.
    pub windows: Vec<Area>,
    /// The number of each of them.
    pub ids: Vec<isize>,
    pub screens: Vec<Area>,
    pub active: Option<Area>,
    /// The screen with the pointer or the window in use.
    pub here: usize,
    /// The whole desktop in the units that windows are placed in.
    pub units: Area,
}

impl Scene {
    pub fn here(&self) -> Option<Area> {
        self.screens.get(self.here).copied()
    }

    /// The window in the middle of a part of the desktop, given in its units.
    pub fn window_at(&self, units: Area) -> Option<isize> {
        let whole = f64::from((self.units[2] - self.units[0]).max(1));
        let scale = self.picture.size[0] as f64 / whole;
        let part = in_pixels(units, self.units, scale);
        let middle = [(part[0] + part[2]) / 2, (part[1] + part[3]) / 2];
        let at = super::choose::at(&self.windows, middle)?;
        self.ids.get(at).copied()
    }
}

pub fn locked() -> bool {
    if let Some(ours) = ours::get() {
        return ours.desk().locked;
    }
    // Other desktops say so on the session bus.
    let Ok(bus) = Bus::session() else {
        return false;
    };
    [
        ("org.cinnamon.ScreenSaver", "/org/cinnamon/ScreenSaver"),
        ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
        (
            "org.freedesktop.ScreenSaver",
            "/org/freedesktop/ScreenSaver",
        ),
    ]
    .into_iter()
    .any(|(name, path)| screen_saver_on(&bus, name, path))
}

fn screen_saver_on(bus: &Bus, name: &str, path: &str) -> bool {
    let daemon = Proxy::new(
        bus,
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
    );
    // Asking a name that nobody has would start a screen saver.
    let running = daemon.and_then(|daemon| daemon.call::<_, _, bool>("NameHasOwner", &name));
    running.unwrap_or(false)
        && Proxy::new(bus, name, path, name)
            .and_then(|saver| saver.call::<_, _, bool>("GetActive", &()))
            .unwrap_or(false)
}

/// Takes the picture, without the pictures that are kept on the screen.
pub fn capture() -> Result<Scene, String> {
    if locked() {
        return Err(LOCKED.into());
    }
    let windows = wm::get();
    let kept = put_aside(windows);
    let scene = read(windows);
    for id in kept {
        if let Err(error) = windows.apply(Op::Activate, id) {
            crate::log(&error);
        }
    }
    // It may have been locked in the meantime.
    if locked() {
        return Err(LOCKED.into());
    }
    scene
}

/// Shows this window in front of the others.
pub fn bring(window: isize) {
    if let Err(error) = wm::get().apply(Op::Activate, window) {
        crate::log(&error);
    }
}

/// What this part of the desktop looks like now.
pub fn area(units: Area) -> Result<Picture, String> {
    if locked() {
        return Err(LOCKED.into());
    }
    if let Some(ours) = ours::get() {
        let (size, pixels) = ours.picture(units, false)?;
        return Picture::new(size, pixels);
    }
    let server = x11::server().ok_or(NO_PICTURE)?;
    let [left, top, right, bottom] = units;
    let side = |from: i32, to: i32| u16::try_from(to - from).map_err(|_| NO_PICTURE);
    let size = [side(left, right)?, side(top, bottom)?];
    let place = [left, top].map(|at| at as i16);
    let format = ImageFormat::Z_PIXMAP;
    let image = server.connection.get_image(
        format,
        server.root,
        place[0],
        place[1],
        size[0],
        size[1],
        !0,
    );
    let reply = image.ok().and_then(|cookie| cookie.reply().ok());
    let mut pixels = reply.ok_or(NO_PICTURE)?.data;
    to_rgba(&mut pixels);
    Picture::new(size.map(usize::from), pixels)
}

/// Turns the wheel over a place, and gives the pointer back at the end.
pub struct Scroller {
    at: [i32; 2],
    /// Where the pointer was, when the X server knows.
    before: Option<[i32; 2]>,
}

/// The wheel button that goes down.
const DOWN: u8 = 5;

impl Scroller {
    pub fn start(at: [i32; 2]) -> Result<Self, String> {
        let scroller = Self {
            at,
            before: pointer(),
        };
        match ours::get() {
            Some(ours) => ours.ask(&ours::Ask::Scroll { at, clicks: 0 })?,
            None => point(at)?,
        }
        // What is under the pointer may change its look.
        thread::sleep(Duration::from_millis(150));
        Ok(scroller)
    }

    pub fn down(&self, clicks: u32) -> Result<(), String> {
        if let Some(ours) = ours::get() {
            return ours.ask(&ours::Ask::Scroll {
                at: self.at,
                clicks,
            });
        }
        // It must not go to another place that the hand just moved to.
        if self.disturbed() {
            return Ok(());
        }
        for _ in 0..clicks {
            fake(BUTTON_PRESS_EVENT, DOWN, [0, 0])?;
            fake(BUTTON_RELEASE_EVENT, DOWN, [0, 0])?;
        }
        Ok(())
    }

    /// Whether somebody moved the mouse meanwhile.
    pub fn disturbed(&self) -> bool {
        self.before.is_some()
            && pointer().is_some_and(|now| {
                let far = |side: usize| (now[side] - self.at[side]).abs() > 3;
                far(0) || far(1)
            })
    }
}

impl Drop for Scroller {
    fn drop(&mut self) {
        if let Some(before) = self.before.filter(|_| !self.disturbed()) {
            let _ = point(before);
        }
    }
}

fn pointer() -> Option<[i32; 2]> {
    if ours::get().is_some() {
        return None;
    }
    let server = x11::server()?;
    let reply = server.connection.query_pointer(server.root).ok()?;
    let reply = reply.reply().ok()?;
    Some([reply.root_x.into(), reply.root_y.into()])
}

fn point(at: [i32; 2]) -> Result<(), String> {
    fake(MOTION_NOTIFY_EVENT, 0, at)
}

fn fake(kind: u8, button: u8, [x, y]: [i32; 2]) -> Result<(), String> {
    let failed = "The page could not be scrolled.";
    let server = x11::server().ok_or(failed)?;
    let (x, y) = (x as i16, y as i16);
    let connection = &server.connection;
    connection
        .xtest_fake_input(kind, button, CURRENT_TIME, server.root, x, y, 0)
        .ok()
        .and_then(|cookie| cookie.check().ok())
        .ok_or_else(|| failed.into())
}

fn put_aside(windows: &dyn WindowManager) -> Vec<isize> {
    let all = windows.windows().into_iter();
    let kept: Vec<isize> = all
        .filter(|window| window.app_id == KEPT && !window.minimized)
        .map(|window| window.id)
        .filter(|id| windows.apply(Op::Minimize, *id).is_ok())
        .collect();
    if !kept.is_empty() {
        // They need a moment to leave.
        thread::sleep(Duration::from_millis(500));
    }
    kept
}

/// The open windows that can be seen, from the one on top, in desktop units.
fn seen(windows: &dyn WindowManager) -> Vec<(isize, Area)> {
    let (now, _) = windows.workspaces();
    let all = windows.windows();
    let mut order = windows.stack();
    order.reverse();
    order
        .into_iter()
        .filter(|id| {
            all.iter().any(|window| {
                window.id == *id
                    && !window.minimized
                    && window.app_id != KEPT
                    && window.workspace.is_none_or(|workspace| workspace == now)
            })
        })
        .filter_map(|id| Some((id, windows.place_of(id)?.area)))
        .collect()
}

fn read(windows: &dyn WindowManager) -> Result<Scene, String> {
    let displays = windows.displays()?;
    let screens: Vec<Area> = displays
        .iter()
        .map(|display| {
            let all = display.bounds;
            [all.left, all.top, all.right, all.bottom]
        })
        .collect();
    let units = around(&screens).ok_or(NO_PICTURE)?;
    let (picture, pointed, pointer) = match ours::get() {
        Some(ours) => {
            let take = |cursor| {
                let (size, pixels) = ours.picture(units, cursor)?;
                Picture::new(size, pixels)
            };
            (take(false)?, take(true)?, None)
        }
        None => from_x11()?,
    };
    let seen = seen(windows);
    let active = windows.active();
    let scale = picture.size[0] as f64 / f64::from((units[2] - units[0]).max(1));
    let pixels = |area: Area| in_pixels(area, units, scale);
    let active = seen.iter().find(|(id, _)| *id == active).map(|(_, a)| *a);
    let middle = active.map(|a| [(a[0] + a[2]) / 2, (a[1] + a[3]) / 2]);
    let here = pointer
        .or(middle)
        .and_then(|place| super::choose::at(&screens, place))
        .or_else(|| displays.iter().position(|display| display.primary))
        .unwrap_or(0);
    Ok(Scene {
        ids: seen.iter().map(|(id, _)| *id).collect(),
        windows: seen.iter().map(|(_, area)| pixels(*area)).collect(),
        screens: screens.into_iter().map(pixels).collect(),
        active: active.map(pixels),
        here,
        units,
        picture,
        pointed,
    })
}

/// The smallest area with all of them in it.
fn around(screens: &[Area]) -> Option<Area> {
    screens.iter().copied().reduce(|a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })
}

fn in_pixels(area: Area, units: Area, scale: f64) -> Area {
    [0, 1, 2, 3].map(|side| (f64::from(area[side] - units[side % 2]) * scale).round() as i32)
}

/// Blue comes first on the X server, and the fourth byte means nothing.
fn to_rgba(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
}

type Taken = (Picture, Picture, Option<[i32; 2]>);

fn from_x11() -> Result<Taken, String> {
    let server = x11::server().ok_or(NO_PICTURE)?;
    let failed = |_| NO_PICTURE.to_owned();
    let size = server
        .connection
        .get_geometry(server.root)
        .map_err(failed)?
        .reply()
        .map_err(|_| NO_PICTURE)?;
    let (width, height) = (size.width, size.height);
    let mut pixels = server
        .connection
        .get_image(ImageFormat::Z_PIXMAP, server.root, 0, 0, width, height, !0)
        .map_err(failed)?
        .reply()
        .map_err(|_| NO_PICTURE)?
        .data;
    to_rgba(&mut pixels);
    let picture = Picture::new([width.into(), height.into()], pixels)?;
    let mut pointed = picture.clone();
    let pointer = server
        .connection
        .query_pointer(server.root)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| [i32::from(reply.root_x), i32::from(reply.root_y)]);
    if let Some(place) = pointer {
        arrow(&mut pointed, place);
    }
    Ok((picture, pointed, pointer))
}

/// The X server keeps its pointer to itself, so this one stands for it.
fn arrow(picture: &mut Picture, [x, y]: [i32; 2]) {
    const SHAPE: [&str; 17] = [
        "#",
        "##",
        "#.#",
        "#..#",
        "#...#",
        "#....#",
        "#.....#",
        "#......#",
        "#.......#",
        "#........#",
        "#.....####",
        "#..#..#",
        "#.# #..#",
        "##  #..#",
        "#    #..#",
        "     #..#",
        "      ##",
    ];
    for (row, line) in SHAPE.iter().enumerate() {
        for (column, mark) in line.chars().enumerate() {
            let color = match mark {
                '#' => [0, 0, 0],
                '.' => [255, 255, 255],
                _ => continue,
            };
            picture.mix(x + column as i32, y + row as i32, color, 255);
        }
    }
}

/// A window over all screens, for a picture that stands still.
pub fn cover(title: &'static str, units: Area) -> egui::ViewportBuilder {
    let ours = ours::get().is_some();
    let scale = crate::native::dpi();
    let place = egui::Rect::from_min_max(
        egui::pos2(units[0] as f32, units[1] as f32),
        egui::pos2(units[2] as f32, units[3] as f32),
    );
    if ours {
        crate::native::dress_panel(title, place);
    }
    let viewport = egui::ViewportBuilder::default()
        .with_title(title)
        .with_decorations(false)
        .with_resizable(false)
        .with_taskbar(false)
        .with_always_on_top()
        .with_position((place.min.to_vec2() / scale).to_pos2())
        .with_inner_size(place.size() / scale)
        // It may be larger than one display.
        .with_clamp_size_to_monitor_size(false);
    if ours {
        viewport
    } else {
        // Otherwise the window manager keeps it off the bars.
        viewport.with_override_redirect(true)
    }
}

/// Gives a new window of ours the keyboard. On X11 a window manager keeps it
/// from a window that another program opened, and nobody gives it at all to one
/// that covers the screen.
pub fn take_keyboard(window: isize, covering: bool) {
    if window == 0 || ours::get().is_some() {
        return;
    }
    if !covering {
        if let Err(error) = wm::get().apply(Op::Activate, window) {
            crate::log(&error);
        }
    } else if let Some(server) = x11::server() {
        server.take_focus(window);
    }
}

/// Keeps the window of this process with a picture above the others.
pub fn stay_on_top() {
    let Some(ours) = ours::get() else { return };
    thread::spawn(move || {
        for _ in 0..50 {
            let desk = ours.desk();
            let mut all = desk.windows.iter();
            if let Some(window) = all.find(|window| window.pid == std::process::id()) {
                let ask = ours::Ask::OnTop {
                    id: window.id,
                    on: true,
                };
                if let Err(error) = ours.ask(&ask) {
                    crate::log(&error);
                }
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    });
}

/// Offers this on the clipboard until something else is copied.
pub fn hold(mime: &str, data: Vec<u8>) -> Result<(), String> {
    let failed = |error: &dyn std::fmt::Display| format!("Nothing was copied: {error}");
    let (connection, screen) = x11rb::connect(None).map_err(|error| failed(&error))?;
    let root = connection.setup().roots[screen].root;
    let atom = |name: &str| -> Result<u32, String> {
        let cookie = connection.intern_atom(false, name.as_bytes());
        let reply = cookie.map_err(|error| failed(&error))?.reply();
        Ok(reply.map_err(|error| failed(&error))?.atom)
    };
    let clipboard = atom("CLIPBOARD")?;
    let targets = atom("TARGETS")?;
    let names: &[&str] = if mime == TEXT {
        &[TEXT, "text/plain;charset=utf-8", "text/plain", "STRING"]
    } else {
        &[IMAGE]
    };
    let offered: Vec<u32> = names
        .iter()
        .map(|name| atom(name))
        .collect::<Result<_, _>>()?;
    let window = connection.generate_id().map_err(|error| failed(&error))?;
    let plain = CreateWindowAux::new();
    connection
        .create_window(
            0,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &plain,
        )
        .map_err(|error| failed(&error))?;
    connection
        .set_selection_owner(window, clipboard, CURRENT_TIME)
        .map_err(|error| failed(&error))?;
    let answer = |asked: &SelectionRequestEvent| -> Result<(), x11rb::errors::ConnectionError> {
        // Old programs name no place.
        let place = if asked.property == NONE {
            asked.target
        } else {
            asked.property
        };
        let (mode, to) = (PropMode::REPLACE, asked.requestor);
        let fits = data.len() + 64 < connection.maximum_request_bytes();
        let done = if asked.target == targets {
            let mut all = vec![targets];
            all.extend(&offered);
            connection.change_property32(mode, to, place, AtomEnum::ATOM, &all)?;
            place
        } else if offered.contains(&asked.target) && fits {
            connection.change_property8(mode, to, place, asked.target, &data)?;
            place
        } else {
            NONE
        };
        let notify = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: asked.time,
            requestor: to,
            selection: asked.selection,
            target: asked.target,
            property: done,
        };
        connection.send_event(false, to, EventMask::NO_EVENT, notify)?;
        connection.flush()
    };
    connection.flush().map_err(|error| failed(&error))?;
    loop {
        match connection
            .wait_for_event()
            .map_err(|error| failed(&error))?
        {
            Event::SelectionRequest(asked) => answer(&asked).map_err(|error| failed(&error))?,
            Event::SelectionClear(_) => return Ok(()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_on_the_desktop_become_places_in_the_picture() {
        let screens = [[-100, 0, 0, 80], [0, -20, 200, 100]];
        let units = around(&screens).unwrap();
        assert_eq!(units, [-100, -20, 200, 100]);
        assert_eq!(
            in_pixels([0, -20, 200, 100], units, 2.0),
            [200, 0, 600, 240]
        );
        assert_eq!(around(&[]), None);
    }

    #[test]
    fn the_arrow_stays_inside() {
        let mut picture = Picture::new([4, 4], vec![9; 64]).unwrap();
        arrow(&mut picture, [2, 2]);
        assert_eq!(picture.at(2, 2), Some([0, 0, 0, 9]));
        assert_eq!(picture.at(0, 0), Some([9; 4]));
    }
}
