//! An open app window as the taskbar sees it, shared by every system.
use eframe::egui::ColorImage;
use std::{path::PathBuf, sync::Arc};

#[derive(Clone)]
pub struct Task {
    pub id: isize,
    /// Owner of the top-level window. A packaged child can use a different PID.
    pub pid: u32,
    pub title: String,
    pub app: String,
    pub package: Option<PathBuf>,
    pub sunset_id: Option<&'static str>,
    pub icon: Option<Arc<ColorImage>>,
    pub minimized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Activate,
    Minimize,
    Maximize,
    Restore,
    Close,
    End,
}

pub(crate) const RETAINED_ICON_EDGE: usize = 80;

pub(crate) fn icon_texture(rgba: Vec<u8>, [width, height]: [usize; 2]) -> Option<ColorImage> {
    if rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
        return None;
    }
    let max_edge = width.max(height);
    if max_edge <= RETAINED_ICON_EDGE {
        return Some(ColorImage::from_rgba_premultiplied([width, height], &rgba));
    }
    // Downsample in premultiplied RGBA so transparent edges stay clean.
    let image = image::RgbaImage::from_raw(width as u32, height as u32, rgba)?;
    let scaled = [width, height].map(|edge| (edge * RETAINED_ICON_EDGE / max_edge).max(1));
    let image = image::imageops::resize(
        &image,
        scaled[0] as u32,
        scaled[1] as u32,
        image::imageops::FilterType::Triangle,
    );
    Some(ColorImage::from_rgba_premultiplied(scaled, image.as_raw()))
}
