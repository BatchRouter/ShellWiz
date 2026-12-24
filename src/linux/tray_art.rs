//! Artwork for tray icons.
use eframe::egui::ColorImage;

#[derive(Clone, Default)]
pub(super) struct Artwork {
    pub image: Option<ColorImage>,
    pub sunset_id: Option<&'static str>,
}

pub(super) fn icons(names: &[String]) -> Vec<Artwork> {
    vec![Artwork::default(); names.len()]
}
