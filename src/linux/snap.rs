//! Window placement.
use eframe::egui;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Picker,
    Left,
    Right,
    Maximize,
    Restore,
}

#[derive(Default)]
pub struct Snap;

impl Snap {
    pub fn command(&mut self, _command: Command) -> Result<(), String> {
        Err("Snap is not available on Linux yet.".into())
    }
    pub fn update(&mut self, _ctx: &egui::Context, _auto_drag: bool) -> Option<String> {
        None
    }
}
