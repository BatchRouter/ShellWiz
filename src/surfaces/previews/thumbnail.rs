//! Live window thumbnails composed by DWM over the taskbar window.
use eframe::egui::{Rect, Ui, vec2};
use windows_sys::Win32::{
    Foundation::{HWND, RECT, SIZE},
    Graphics::Dwm::{
        DWM_THUMBNAIL_PROPERTIES, DWM_TNP_RECTDESTINATION, DWM_TNP_VISIBLE,
        DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail,
        DwmUpdateThumbnailProperties,
    },
};

pub struct Thumbnail {
    handle: isize,
    last_rect: Option<[i32; 4]>,
}

impl Thumbnail {
    pub fn register(destination: isize, source: isize) -> Option<Self> {
        let mut handle = 0;
        let status =
            unsafe { DwmRegisterThumbnail(destination as HWND, source as HWND, &mut handle) };
        if status < 0 || handle == 0 {
            return None;
        }
        Some(Self {
            handle,
            last_rect: None,
        })
    }

    pub fn show(&mut self, ui: &Ui, area: Rect, client_size: (i32, i32)) -> bool {
        let scale = ui.ctx().pixels_per_point();
        let mut size = SIZE::default();
        if unsafe { DwmQueryThumbnailSourceSize(self.handle, &mut size) } < 0 {
            return false;
        }
        let Some(rect) = destination_rect(area.shrink(1.0), client_size, scale, size) else {
            return false;
        };
        if self.last_rect == Some(rect) {
            return true;
        }
        let [left, top, right, bottom] = rect;
        let properties = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE,
            rcDestination: RECT {
                left,
                top,
                right,
                bottom,
            },
            fVisible: 1,
            ..Default::default()
        };
        if unsafe { DwmUpdateThumbnailProperties(self.handle, &properties) } < 0 {
            return false;
        }
        self.last_rect = Some(rect);
        true
    }
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        unsafe { DwmUnregisterThumbnail(self.handle) };
    }
}

fn destination_rect(
    area: Rect,
    client_size: (i32, i32),
    scale: f32,
    source: SIZE,
) -> Option<[i32; 4]> {
    if source.cx <= 0 || source.cy <= 0 || !area.is_finite() || !area.is_positive() {
        return None;
    }
    // The egui viewport origin is already the HWND client origin. Pixels per point
    // includes the monitor DPI and egui's zoom. Screen coordinates are irrelevant.
    let src = vec2(source.cx as f32, source.cy as f32);
    let fit = (area.width() / src.x).min(area.height() / src.y);
    let fitted = Rect::from_center_size(area.center(), src * fit);
    let rect = [fitted.left(), fitted.top(), fitted.right(), fitted.bottom()]
        .map(|point| (point * scale).round() as i32);
    let [left, top, right, bottom] = rect;
    (left >= 0
        && top >= 0
        && right <= client_size.0
        && bottom <= client_size.1
        && right > left
        && bottom > top)
        .then_some(rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnail_fits_source_aspect_ratio_in_scaled_client_pixels() {
        let area = Rect::from_min_size(eframe::egui::pos2(10.0, 20.0), vec2(160.0, 100.0));
        let landscape = SIZE { cx: 1920, cy: 1080 };
        assert_eq!(
            destination_rect(area, (300, 180), 1.5, landscape),
            Some([15, 38, 255, 173])
        );
        let portrait = SIZE { cx: 600, cy: 1200 };
        assert_eq!(
            destination_rect(area, (400, 250), 2.0, portrait),
            Some([130, 40, 230, 240])
        );
        assert_eq!(destination_rect(area, (200, 180), 1.5, landscape), None);
        assert_eq!(
            destination_rect(area, (300, 180), 1.5, SIZE::default()),
            None
        );
    }
}
