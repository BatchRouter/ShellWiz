//! A picture in memory: what is taken from the screen and drawn on.

use super::choose::Area;
use std::path::Path;

const BROKEN: &str = "The picture could not be read.";

/// Red, green, blue and alpha of every pixel, row by row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub size: [usize; 2],
    pub pixels: Vec<u8>,
}

impl Picture {
    pub fn new(size: [usize; 2], pixels: Vec<u8>) -> Result<Self, String> {
        let wanted = size[0]
            .checked_mul(size[1])
            .and_then(|count| count.checked_mul(4));
        if size.contains(&0) || wanted != Some(pixels.len()) {
            return Err(BROKEN.into());
        }
        Ok(Self { size, pixels })
    }

    /// The whole of it as an area.
    pub fn whole(&self) -> Area {
        [0, 0, self.size[0] as i32, self.size[1] as i32]
    }

    /// The pixel at a place, or nothing outside.
    pub fn at(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        if x >= self.size[0] || y >= self.size[1] {
            return None;
        }
        let at = (y * self.size[0] + x) * 4;
        self.pixels.get(at..at + 4)?.try_into().ok()
    }

    /// Mixes a color into a pixel. `cover` goes from 0 to 255.
    pub fn mix(&mut self, x: i32, y: i32, color: [u8; 3], cover: u8) {
        if self.at(x, y).is_none() {
            return;
        }
        let at = (y as usize * self.size[0] + x as usize) * 4;
        let cover = u32::from(cover);
        for (old, new) in self.pixels[at..at + 3].iter_mut().zip(color) {
            *old = ((u32::from(*old) * (255 - cover) + u32::from(new) * cover) / 255) as u8;
        }
    }

    /// What is inside of the area, or nothing when none of it is inside.
    pub fn part(&self, area: Area) -> Option<Self> {
        let [left, top, right, bottom] = super::choose::within(area, self.whole())?;
        let size = [(right - left) as usize, (bottom - top) as usize];
        let mut pixels = Vec::with_capacity(size[0] * size[1] * 4);
        for y in top..bottom {
            let start = (y as usize * self.size[0] + left as usize) * 4;
            pixels.extend_from_slice(&self.pixels[start..start + size[0] * 4]);
        }
        Some(Self { size, pixels })
    }

    pub fn image(&self) -> eframe::egui::ColorImage {
        eframe::egui::ColorImage::from_rgba_unmultiplied(self.size, &self.pixels)
    }

    /// The same with at most `side` pixels each way, because a graphics card
    /// takes no larger one.
    pub fn image_within(&self, side: usize) -> eframe::egui::ColorImage {
        let step = self.size[0].max(self.size[1]).div_ceil(side.max(1));
        if step <= 1 {
            return self.image();
        }
        let size = self.size.map(|side| (side / step).max(1));
        let mut pixels = Vec::with_capacity(size[0] * size[1] * 4);
        for y in 0..size[1] {
            for x in 0..size[0] {
                let at = (y * step * self.size[0] + x * step) * 4;
                pixels.extend_from_slice(&self.pixels[at..at + 4]);
            }
        }
        eframe::egui::ColorImage::from_rgba_unmultiplied(size, &pixels)
    }

    pub fn png(&self) -> Result<Vec<u8>, String> {
        let failed = |error: png::EncodingError| format!("The picture was not written: {error}");
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, self.size[0] as u32, self.size[1] as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(failed)?;
        writer.write_image_data(&self.pixels).map_err(failed)?;
        writer.finish().map_err(failed)?;
        Ok(bytes)
    }

    /// The width and height, four bytes each, then the pixels. Much faster
    /// than PNG for the way from one of our processes to the next.
    pub fn raw(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(8 + self.pixels.len());
        for side in self.size {
            bytes.extend((side as u32).to_le_bytes());
        }
        bytes.extend_from_slice(&self.pixels);
        bytes
    }

    fn from_raw(mut bytes: Vec<u8>) -> Result<Self, String> {
        let side = |at: usize| {
            let four = bytes.get(at..at + 4)?.try_into().ok()?;
            Some(u32::from_le_bytes(four) as usize)
        };
        let size = [side(0).ok_or(BROKEN)?, side(4).ok_or(BROKEN)?];
        bytes.drain(..8);
        Self::new(size, bytes)
    }

    /// Reads what `raw` wrote, and deletes the file.
    pub fn take_from(file: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(file).map_err(|_| BROKEN.to_owned());
        let _ = std::fs::remove_file(file);
        Self::from_raw(bytes?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbered() -> Picture {
        let pixels = (0..12).flat_map(|n| [n, n, n, 255]).collect();
        Picture::new([4, 3], pixels).unwrap()
    }

    #[test]
    fn a_part_holds_the_pixels_of_that_place() {
        let part = numbered().part([1, 1, 3, 9]).unwrap();
        assert_eq!(part.size, [2, 2]);
        assert_eq!(part.at(0, 0), Some([5, 5, 5, 255]));
        assert_eq!(part.at(1, 1), Some([10, 10, 10, 255]));
        assert_eq!(numbered().part([9, 9, 12, 12]), None);
    }

    #[test]
    fn the_way_to_the_next_process_changes_nothing() {
        let picture = numbered();
        assert_eq!(Picture::from_raw(picture.raw()), Ok(picture.clone()));
        assert!(Picture::from_raw(vec![1, 0, 0]).is_err());
        assert!(Picture::new([2, 2], vec![0; 3]).is_err());
        assert!(picture.png().unwrap().starts_with(b"\x89PNG"));
    }

    #[test]
    fn a_color_is_mixed_in_and_never_outside() {
        let mut picture = numbered();
        picture.mix(0, 0, [200, 100, 0], 255);
        picture.mix(-1, 0, [200, 100, 0], 255);
        picture.mix(4, 0, [200, 100, 0], 255);
        assert_eq!(picture.at(0, 0), Some([200, 100, 0, 255]));
        assert_eq!(picture.at(3, 0), Some([3, 3, 3, 255]));
    }
}
