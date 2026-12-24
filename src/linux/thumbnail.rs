//! Live window thumbnails.
use eframe::egui::{Rect, Ui};

pub struct Thumbnail;

impl Thumbnail {
    pub fn register(_destination: isize, _source: isize) -> Option<Self> {
        None
    }

    pub fn show(&mut self, _ui: &Ui, _area: Rect, _client_size: (i32, i32)) -> bool {
        false
    }
}
