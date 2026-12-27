//! A small and very soft copy of what each display shows behind its windows.
//! The program that draws the desktop writes it, and the taskbar reads it.
use eframe::egui::{ColorImage, Pos2, Rect, pos2};
use image::{Rgb, RgbImage, imageops};
use std::{fs, path::PathBuf};

pub const WIDTH: usize = 96;
pub const HEIGHT: usize = 54;
const COLORS: usize = WIDTH * HEIGHT * 3;
/// Four numbers for the place, and the colors.
const ENTRY: usize = 16 + COLORS;
const MOST: usize = 16;
/// So soft that nobody can read or recognize what is on the picture.
const SOFT: f32 = 2.5;

/// What is behind the windows of one display.
#[derive(Clone, Debug, PartialEq)]
pub struct Soft {
    /// In pixels of the whole desktop.
    pub area: Rect,
    /// `WIDTH` times `HEIGHT` colors, three bytes each.
    pub colors: Vec<u8>,
}

pub fn file() -> Option<PathBuf> {
    Some(shellwiz::settings_dir()?.join("picture-soft.bin"))
}

/// Remembers what each display shows: left, top, right and bottom, and the
/// picture. An empty list takes the last one away.
pub fn keep<'a>(pictures: impl IntoIterator<Item = ([i32; 4], &'a ColorImage)>) {
    let Some(path) = file() else { return };
    let bytes = pack(pictures);
    if fs::read(&path).unwrap_or_default() == bytes {
        return;
    }
    if let Err(error) = crate::looks::save(&path, &bytes) {
        crate::log(&format!("The soft picture was not saved: {error}"));
    }
}

fn pack<'a>(pictures: impl IntoIterator<Item = ([i32; 4], &'a ColorImage)>) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (area, picture) in pictures.into_iter().take(MOST) {
        if let Some(small) = soft(picture) {
            area.iter()
                .for_each(|side| bytes.extend(side.to_le_bytes()));
            bytes.extend(small.as_raw());
        }
    }
    bytes
}

/// Without a display whose part is cut off.
pub fn read() -> Vec<Soft> {
    let bytes = file().and_then(|path| {
        let size = fs::metadata(&path).ok()?.len();
        (size <= (MOST * ENTRY) as u64)
            .then(|| fs::read(&path).ok())
            .flatten()
    });
    unpack(&bytes.unwrap_or_default())
}

fn unpack(bytes: &[u8]) -> Vec<Soft> {
    let entry = |bytes: &[u8; ENTRY]| {
        let side = |at: usize| {
            let number = bytes[at * 4..][..4].try_into().unwrap_or_default();
            i32::from_le_bytes(number) as f32
        };
        let corner = |x, y| -> Pos2 { pos2(side(x), side(y)) };
        let area = Rect::from_min_max(corner(0, 1), corner(2, 3));
        area.is_positive().then(|| Soft {
            area,
            colors: bytes[16..].to_vec(),
        })
    };
    bytes.as_chunks().0.iter().filter_map(entry).collect()
}

pub fn soft(picture: &ColorImage) -> Option<RgbImage> {
    let [width, height] = picture.size;
    if width == 0 || height == 0 {
        return None;
    }
    // Each point is the middle of its part of the picture.
    let part = |at: u32, length: usize, points: usize| {
        let edge = |at: usize| at * length / points;
        let start = edge(at as usize).min(length - 1);
        start..edge(at as usize + 1).max(start + 1)
    };
    let small = RgbImage::from_fn(WIDTH as u32, HEIGHT as u32, |x, y| {
        let mut sum = [0u32; 3];
        let mut count = 0;
        // Every third pixel is enough for something this soft.
        for row in part(y, height, HEIGHT).step_by(3) {
            for pixel in picture.pixels[row * width..][part(x, width, WIDTH)]
                .iter()
                .step_by(3)
            {
                let color = [pixel.r(), pixel.g(), pixel.b()];
                sum.iter_mut()
                    .zip(color)
                    .for_each(|(sum, own)| *sum += u32::from(own));
                count += 1;
            }
        }
        Rgb(sum.map(|sum| (sum / count) as u8))
    });
    Some(imageops::blur(&small, SOFT))
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Color32;

    #[test]
    fn every_display_is_read_back_and_a_cut_file_has_one_less() {
        let picture = |color| ColorImage::filled([200, 100], color);
        let (red, blue) = (picture(Color32::RED), picture(Color32::BLUE));
        let bytes = pack([([-1920, 0, 0, 1080], &red), ([0, 0, 2560, 1440], &blue)]);
        let found = unpack(&bytes);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].area.left(), -1920.);
        assert_eq!(found[1].area.size(), eframe::egui::vec2(2560., 1440.));
        assert!(found[0].colors[0] > 250 && found[1].colors[2] > 250);
        assert_eq!(unpack(&bytes[..bytes.len() - 1]).len(), 1);
        assert!(unpack(&[]).is_empty());
        // A display without any room.
        assert!(unpack(&pack([([5, 5, 5, 5], &red)])).is_empty());
        let empty = ColorImage::filled([0, 0], Color32::RED);
        assert!(pack([([0, 0, 9, 9], &empty)]).is_empty());
    }

    #[test]
    fn every_size_becomes_the_same_small_one() {
        for size in [[1, 1], [50, 20], [96, 54], [1921, 1083]] {
            let picture = ColorImage::filled(size, Color32::from_rgb(200, 100, 50));
            let small = soft(&picture).unwrap();
            assert_eq!(small.as_raw().len(), COLORS);
            let near = |pixel: &Rgb<u8>| {
                let far = |(own, wanted): (u8, u8)| own.abs_diff(wanted) <= 1;
                pixel.0.into_iter().zip([200, 100, 50]).all(far)
            };
            assert!(small.pixels().all(near), "{size:?}");
        }
        assert!(soft(&ColorImage::filled([0, 0], Color32::BLACK)).is_none());
    }

    #[test]
    fn the_left_side_stays_left_and_small_things_disappear() {
        let mut picture = ColorImage::filled([960, 540], Color32::BLACK);
        for (at, pixel) in picture.pixels.iter_mut().enumerate() {
            if at % 960 < 480 {
                *pixel = Color32::RED;
            } else if (700..706).contains(&(at % 960)) && (200..206).contains(&(at / 960)) {
                *pixel = Color32::WHITE;
            }
        }
        let small = soft(&picture).unwrap();
        assert!(small.get_pixel(5, 27).0[0] > 240 && small.get_pixel(60, 40).0[0] < 10);
        assert!(small.get_pixel(70, 20).0.iter().all(|value| *value < 20));
    }
}
