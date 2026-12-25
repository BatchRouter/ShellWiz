//! What ShellWiz needs from the display server. X11 and Wayland each have an
//! implementation, chosen once at startup.
use crate::{displays::Display, snap, window::Op};
use eframe::egui::ColorImage;
use std::sync::{Arc, OnceLock};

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
}

pub use crate::layouts::Bounds;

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
}

pub fn get() -> &'static dyn WindowManager {
    static CURRENT: OnceLock<Box<dyn WindowManager>> = OnceLock::new();
    &**CURRENT.get_or_init(|| match x11::Server::connect() {
        Ok(server) => Box::new(server),
        Err(error) => {
            crate::log(&format!("No window manager connection: {error}"));
            Box::new(Missing)
        }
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
}
