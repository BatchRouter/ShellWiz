//! What ShellWiz needs from the display server. X11 and Wayland each have an
//! implementation, chosen once at startup.
use crate::{displays::Display, snap, window::Op};
use eframe::egui::ColorImage;
use std::sync::{Arc, OnceLock};

#[path = "ours.rs"]
pub mod ours;
#[path = "x11.rs"]
pub mod x11;

/// One app window. `id` is stable while the window exists and never 0.
#[derive(Clone, Default)]
pub struct Window {
    pub id: isize,
    /// 0 when the display server does not say.
    pub pid: u32,
    pub title: String,
    /// Wayland app ID or X11 class, used to find the matching `.desktop` file.
    pub app_id: String,
    /// X11 instance. A browser gives each web app its own.
    pub instance: String,
    pub icon: Option<Arc<ColorImage>>,
    pub minimized: bool,
    pub maximized: bool,
    /// Counted from 0. `None` when it is on all workspaces.
    pub workspace: Option<usize>,
    /// It belongs to another window.
    pub dialog: bool,
}

impl Window {
    /// What the app of the window is known by. A web app has a name of its own
    /// beside the one of its browser.
    pub fn known_as(&self) -> &str {
        let index = shellwiz::catalog::desktop_entry::index();
        if index.for_instance(&self.instance).is_some() {
            &self.instance
        } else {
            &self.app_id
        }
    }
}

pub use crate::layouts::Bounds;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub area: Bounds,
    pub maximized: bool,
}

pub trait WindowManager: Send + Sync {
    fn windows(&self) -> Vec<Window>;
    /// The focused app window, or 0.
    fn active(&self) -> isize;
    /// `Op::End` is handled by the caller and never sent here.
    fn apply(&self, op: Op, id: isize) -> Result<(), String>;
    fn displays(&self) -> Result<Vec<Display>, String>;
    /// The primary display without space taken by panels.
    fn work_area(&self) -> Bounds;
    /// Every command except `Picker`, which only opens ShellWiz's own panel.
    fn snap(&self, id: isize, command: snap::Command) -> Result<(), String>;
    /// The free part of the display that a window is on.
    fn free_around(&self, id: isize) -> Option<Bounds>;
    /// Where a window is, with its header.
    fn place_of(&self, id: isize) -> Option<Place>;
    fn put(&self, id: isize, place: Place) -> Result<(), String>;
    /// All windows, from the lowest to the one on top.
    fn stack(&self) -> Vec<isize>;
    /// The workspace that is shown, counted from 0, and how many there are.
    fn workspaces(&self) -> (usize, usize) {
        (0, 1)
    }
    fn show_workspace(&self, _number: usize) -> Result<(), String> {
        Err(NO_WORKSPACES.into())
    }
    fn set_workspaces(&self, _count: usize) -> Result<(), String> {
        Err(NO_WORKSPACES.into())
    }
    /// `None` shows the window on all workspaces.
    fn move_to(&self, _id: isize, _workspace: Option<usize>) -> Result<(), String> {
        Err(NO_WORKSPACES.into())
    }
}

const NO_WORKSPACES: &str = "This window manager has no workspaces.";

pub fn get() -> &'static dyn WindowManager {
    if let Some(ours) = ours::get() {
        return ours;
    }
    static CURRENT: OnceLock<Box<dyn WindowManager>> = OnceLock::new();
    &**CURRENT.get_or_init(|| match x11::Server::connect() {
        Ok(server) => Box::new(server),
        Err(error) => {
            crate::log(&format!("No window manager connection: {error}"));
            Box::new(Missing)
        }
    })
}

/// The screen under the middle of a window, or the closest one.
pub(crate) fn nearest(screens: &[Bounds], [left, top, right, bottom]: Bounds) -> Option<Bounds> {
    let (x, y) = ((left + right) / 2, (top + bottom) / 2);
    screens.iter().copied().min_by_key(|&[l, t, r, b]| {
        let (dx, dy) = (x - x.clamp(l, r - 1), y - y.clamp(t, b - 1));
        i64::from(dx).pow(2) + i64::from(dy).pow(2)
    })
}

struct Missing;

impl WindowManager for Missing {
    fn windows(&self) -> Vec<Window> {
        Vec::new()
    }
    fn active(&self) -> isize {
        0
    }
    fn apply(&self, _: Op, _: isize) -> Result<(), String> {
        Err("The taskbar is not connected to a window manager.".into())
    }
    fn displays(&self) -> Result<Vec<Display>, String> {
        Err("No displays found.".into())
    }
    fn work_area(&self) -> Bounds {
        [0, 0, 1280, 720]
    }
    fn snap(&self, _: isize, _: snap::Command) -> Result<(), String> {
        Err("The taskbar is not connected to a window manager.".into())
    }
    fn free_around(&self, _: isize) -> Option<Bounds> {
        None
    }
    fn place_of(&self, _: isize) -> Option<Place> {
        None
    }
    fn put(&self, _: isize, _: Place) -> Result<(), String> {
        Err("There is no display server.".into())
    }
    fn stack(&self) -> Vec<isize> {
        Vec::new()
    }
}
