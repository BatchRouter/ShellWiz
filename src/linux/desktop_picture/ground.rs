//! A small, soft copy of the background for the lock screen, which opens no
//! picture files itself. The layout is described in LoginWiz.
use super::Screens;
use eframe::egui::ColorImage;
use image::{Rgb, RgbImage, imageops};
use std::{fs, io, path::PathBuf};

const WIDTH: u32 = 96;
const HEIGHT: u32 = 54;
/// So soft that nobody can read or recognize what is on the picture.
const SOFT: f32 = 2.5;

fn path() -> Option<PathBuf> {
    let cache = shellwiz::native::absolute("XDG_CACHE_HOME")
        .or_else(|| Some(shellwiz::native::absolute("HOME")?.join(".cache")))?;
    Some(cache.join("loginwiz/ground"))
}

/// Keeps the picture of the first display, or takes it away.
pub fn keep(pictures: &Screens<ColorImage>, wanted: bool) {
    let Some(path) = path() else {
        return;
    };
    let picture = pictures.first().filter(|_| wanted);
    let done = match picture.and_then(|(_, picture)| soft(picture)) {
        Some(small) if fs::read(&path).is_ok_and(|now| now == *small.as_raw()) => Ok(()),
        Some(small) => crate::widgets::replace(&path, small.as_raw()),
        None => fs::remove_file(&path).or_else(|error| match error.kind() {
            io::ErrorKind::NotFound => Ok(()),
            _ => Err(error),
        }),
    };
    if let Err(error) = done {
        crate::log(&format!("The picture for the lock screen: {error}"));
    }
}

fn soft(picture: &ColorImage) -> Option<RgbImage> {
    let [width, height] = picture.size;
    if width == 0 || height == 0 {
        return None;
    }
    // Each point is the middle of its part of the picture.
    let part = |at: u32, length: usize, points: u32| {
        let edge = |at: u32| at as usize * length / points as usize;
        let start = edge(at).min(length - 1);
        start..edge(at + 1).max(start + 1)
    };
    let small = RgbImage::from_fn(WIDTH, HEIGHT, |x, y| {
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
    fn every_size_becomes_the_same_small_one() {
        for size in [[1, 1], [50, 20], [96, 54], [1921, 1083]] {
            let picture = ColorImage::filled(size, Color32::from_rgb(200, 100, 50));
            let small = soft(&picture).unwrap();
            assert_eq!(small.as_raw().len(), 96 * 54 * 3);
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
