//! Turns the face into the pixels of one screen.
use egui::{Context, Pos2, RawInput, Rect, vec2};

use crate::{face::Face, raster::Raster};

pub struct Brush {
    context: Context,
    raster: Raster,
}

impl Brush {
    pub fn new() -> Self {
        let context = Context::default();
        wiz_ui::configure_product_local(&context, wiz_ui::Product::ShellWiz);
        Self {
            context,
            raster: Raster::default(),
        }
    }

    /// Fills all of `out`, which has four bytes for each of the `size` pixels.
    pub fn draw(&mut self, face: &Face, size: [usize; 2], scale: f32, out: &mut [u8]) {
        let points = vec2(size[0] as f32, size[1] as f32) / scale;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, points)),
            ..RawInput::default()
        };
        let viewport = input.viewports.entry(input.viewport_id).or_default();
        viewport.native_pixels_per_point = Some(scale);
        let output = self.context.run_ui(input, |ui| face.show(ui));
        self.raster.update(&output.textures_delta);
        let shapes = self.context.tessellate(output.shapes, scale);
        self.raster.draw(out, size, scale, &shapes);
        let palette = wiz_ui::palette(&self.context);
        under(out, size, [palette.panel, palette.bg]);
    }
}

/// Puts the colors, from the top one to the bottom one, behind the picture.
fn under(out: &mut [u8], [width, height]: [usize; 2], colors: [egui::Color32; 2]) {
    let [top, bottom] = colors.map(|color| [color.b(), color.g(), color.r()].map(f32::from));
    for (y, row) in out.chunks_mut(width.max(1) * 4).enumerate() {
        let part = y as f32 / height.max(1) as f32;
        let behind: [f32; 3] = std::array::from_fn(|i| top[i] + (bottom[i] - top[i]) * part);
        let plain = behind.map(|value| value.round() as u8);
        for pixel in row.as_chunks_mut::<4>().0 {
            let rest = 1.0 - f32::from(pixel[3]) / 255.0;
            for i in 0..3 {
                pixel[i] = if pixel[3] == 0 {
                    plain[i]
                } else {
                    (f32::from(pixel[i]) + behind[i] * rest).round().min(255.0) as u8
                };
            }
            pixel[3] = 255;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::Mood;

    #[test]
    fn every_pixel_is_opaque_and_the_letters_are_there() {
        let mut brush = Brush::new();
        let mut face = Face {
            time: "21:59".into(),
            date: "Friday, 25 December".into(),
            name: "Ada Lovelace".into(),
            ..Face::default()
        };
        let mut shots = Vec::new();
        for mood in [Mood::Ready, Mood::Wrong("Not right".into())] {
            for letters in [0, 5] {
                face.mood = mood.clone();
                face.letters = letters;
                let mut out = vec![0; 640 * 480 * 4];
                brush.draw(&face, [640, 480], 1.0, &mut out);
                assert!(out.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 255));
                assert!(!shots.contains(&out), "{mood:?} {letters}");
                shots.push(out);
            }
        }
    }

    #[test]
    fn a_screen_without_a_size_does_no_harm() {
        Brush::new().draw(&Face::default(), [0, 0], 1.0, &mut []);
    }

    /// `cargo test -- --ignored picture` writes what the screen looks like.
    #[test]
    #[ignore = "makes pictures to look at"]
    fn picture() {
        let folder = std::env::var("PICTURES").unwrap_or_else(|_| "target".into());
        let face = |mood, letters| Face {
            time: "21:59".into(),
            date: "Friday, 25 December".into(),
            name: "Ada Lovelace".into(),
            letters,
            mood,
            caps: letters > 0,
            layout: "SE".into(),
            ..Face::default()
        };
        let shots = [
            ("ready", face(Mood::Ready, 0), 1.0),
            ("typing", face(Mood::Ready, 9), 1.0),
            ("checking", face(Mood::Checking, 9), 2.0),
            (
                "wrong",
                face(Mood::Wrong("That was not right. Try again.".into()), 0),
                1.0,
            ),
        ];
        for (name, face, scale) in shots {
            let size = [1280, 720].map(|side| (side as f32 * scale) as usize);
            let mut out = vec![0; size[0] * size[1] * 4];
            Brush::new().draw(&face, size, scale, &mut out);
            let mut text = format!("P6 {} {} 255\n", size[0], size[1]).into_bytes();
            for pixel in out.as_chunks::<4>().0 {
                text.extend([pixel[2], pixel[1], pixel[0]]);
            }
            std::fs::write(format!("{folder}/lock-{name}.ppm"), text).unwrap();
        }
    }
}
