//! The pictures of the mouse pointer, from the theme that the user has chosen.

use std::collections::HashMap;

use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    input::pointer::CursorIcon,
    utils::{Logical, Point, Transform},
};
use xcursor::{CursorTheme, parser::Image};

/// One picture with the point in it that clicks.
#[derive(Clone)]
pub struct Pointer {
    pub picture: MemoryRenderBuffer,
    pub hot: Point<i32, Logical>,
}

pub struct Pointers {
    theme: CursorTheme,
    /// Its height, for a screen with scale 1.
    size: u32,
    ready: HashMap<(CursorIcon, u32), Pointer>,
}

impl Pointers {
    pub fn new() -> Self {
        let name = std::env::var("XCURSOR_THEME").unwrap_or_else(|_| "default".into());
        let size = std::env::var("XCURSOR_SIZE")
            .ok()
            .and_then(|size| size.parse().ok());
        let mut all = Self {
            theme: CursorTheme::load(&name),
            size: 24,
            ready: HashMap::new(),
        };
        all.choose(&name, size.unwrap_or(24));
        all
    }

    pub fn choose(&mut self, theme: &str, size: u32) {
        self.theme = CursorTheme::load(theme);
        if (8..=256).contains(&size) {
            self.size = size;
        }
        self.ready.clear();
    }

    pub fn get(&mut self, icon: CursorIcon, scale: f64) -> Pointer {
        let times = scale.ceil().max(1.0) as u32;
        let key = (icon, times);
        if let Some(pointer) = self.ready.get(&key) {
            return pointer.clone();
        }
        let wanted = self.size * times;
        let image = self
            .read(icon.name(), wanted)
            .or_else(|| {
                icon.alt_names()
                    .iter()
                    .find_map(|name| self.read(name, wanted))
            })
            .or_else(|| self.read("default", wanted))
            .or_else(|| self.read("left_ptr", wanted))
            .unwrap_or_else(|| arrow(wanted));
        let size = (image.width as i32, image.height as i32);
        let times = times as i32;
        let picture = MemoryRenderBuffer::from_slice(
            &image.pixels_rgba,
            Fourcc::Abgr8888,
            size,
            times,
            Transform::Normal,
            None,
        );
        let hot = (image.xhot as i32 / times, image.yhot as i32 / times).into();
        let pointer = Pointer { picture, hot };
        self.ready.insert(key, pointer.clone());
        pointer
    }

    fn read(&self, name: &str, wanted: u32) -> Option<Image> {
        let file = std::fs::read(self.theme.load_icon(name)?).ok()?;
        let images = xcursor::parser::parse_xcursor(&file)?;
        images
            .into_iter()
            .min_by_key(|image| image.size.abs_diff(wanted))
    }
}

/// A plain arrow for a computer without any theme.
fn arrow(size: u32) -> Image {
    let (width, height) = (size * 5 / 8, size);
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let inside = x <= y && y < height * 3 / 4 + x / 3;
            let rim = x < 2 || x + 2 > y || y + 2 >= height * 3 / 4 + x / 3;
            let shade = if rim { 0 } else { 255 };
            pixels.extend(if inside {
                [shade, shade, shade, 255]
            } else {
                [0; 4]
            });
        }
    }
    Image {
        size,
        width,
        height,
        xhot: 0,
        yhot: 0,
        delay: 0,
        pixels_rgba: pixels,
        pixels_argb: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_choice_forgets_the_old_pictures() {
        let mut pointers = Pointers::new();
        pointers.choose("there is no such theme", 24);
        pointers.get(CursorIcon::Default, 1.0);
        pointers.choose("there is no such theme", 48);
        assert_eq!((pointers.size, pointers.ready.len()), (48, 0));
        // One that no hand could hold is not taken.
        pointers.choose("there is no such theme", 4000);
        assert_eq!(pointers.size, 48);
    }
}
