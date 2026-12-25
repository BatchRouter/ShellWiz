//! Draws what egui made into plain pixels.
//!
//! A header changes only when its name, its size or the button under the
//! pointer does. Drawing it without the graphics card keeps it apart from the
//! way the screen is drawn, and it looks the same with every driver.

use std::collections::HashMap;

use egui::{
    ClippedPrimitive, Color32, ImageData, Rect, TextureId, TexturesDelta, epaint::Primitive,
};

struct Texture {
    size: [usize; 2],
    pixels: Vec<Color32>,
}

impl Texture {
    /// The color at `u` and `v` between 0 and 1, mixed from four pixels.
    fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let [w, h] = self.size;
        let (x, y) = (
            (u * w as f32 - 0.5).clamp(0.0, w as f32 - 1.0),
            (v * h as f32 - 0.5).clamp(0.0, h as f32 - 1.0),
        );
        let (left, top) = (x as usize, y as usize);
        let (right, bottom) = ((left + 1).min(w - 1), (top + 1).min(h - 1));
        let (across, down) = (x - left as f32, y - top as f32);
        let at = |x: usize, y: usize| self.pixels[y * w + x].to_array();
        let (a, b, c, d) = (
            at(left, top),
            at(right, top),
            at(left, bottom),
            at(right, bottom),
        );
        std::array::from_fn(|i| {
            let upper = f32::from(a[i]) * (1.0 - across) + f32::from(b[i]) * across;
            let lower = f32::from(c[i]) * (1.0 - across) + f32::from(d[i]) * across;
            (upper * (1.0 - down) + lower * down) / 255.0
        })
    }
}

/// The pictures egui draws with: its letters and the app icons.
#[derive(Default)]
pub struct Raster {
    textures: HashMap<TextureId, Texture>,
}

impl Raster {
    pub fn update(&mut self, delta: &TexturesDelta) {
        for (id, change) in &delta.set {
            let ImageData::Color(image) = &change.image;
            let [w, h] = image.size;
            if let Some([left, top]) = change.pos {
                if let Some(texture) = self.textures.get_mut(id) {
                    for y in 0..h {
                        let to = (top + y) * texture.size[0] + left;
                        texture.pixels[to..to + w]
                            .copy_from_slice(&image.pixels[y * w..(y + 1) * w]);
                    }
                }
            } else if w > 0 && h > 0 {
                let pixels = image.pixels.clone();
                self.textures.insert(
                    *id,
                    Texture {
                        size: image.size,
                        pixels,
                    },
                );
            }
        }
        for id in &delta.free {
            self.textures.remove(id);
        }
    }

    /// Fills `out`, `size` pixels of blue, green, red and alpha each.
    pub fn draw(&self, out: &mut [u8], size: [usize; 2], scale: f32, shapes: &[ClippedPrimitive]) {
        out.fill(0);
        for shape in shapes {
            let Primitive::Mesh(mesh) = &shape.primitive else {
                continue;
            };
            let Some(texture) = self.textures.get(&mesh.texture_id) else {
                continue;
            };
            let clip = pixels(shape.clip_rect, scale, size);
            for corner in mesh.indices.as_chunks::<3>().0 {
                let corners = corner.map(|i| mesh.vertices[i as usize]);
                triangle(out, size[0], clip, scale, texture, &corners);
            }
        }
    }
}

/// The first and last pixel of `area` in each direction.
fn pixels(area: Rect, scale: f32, size: [usize; 2]) -> [[i32; 2]; 2] {
    let edge = |value: f32, most: usize| (value * scale).round().clamp(0.0, most as f32) as i32;
    [
        [edge(area.min.x, size[0]), edge(area.max.x, size[0])],
        [edge(area.min.y, size[1]), edge(area.max.y, size[1])],
    ]
}

fn triangle(
    out: &mut [u8],
    width: usize,
    clip: [[i32; 2]; 2],
    scale: f32,
    texture: &Texture,
    corners: &[egui::epaint::Vertex; 3],
) {
    let at = corners.map(|corner| [corner.pos.x * scale, corner.pos.y * scale]);
    let side = |a: [f32; 2], b: [f32; 2], p: [f32; 2]| {
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    };
    let whole = side(at[0], at[1], at[2]);
    if whole == 0.0 || !whole.is_finite() {
        return;
    }
    let range = |axis: usize| {
        let least = at.iter().map(|p| p[axis]).fold(f32::MAX, f32::min);
        let most = at.iter().map(|p| p[axis]).fold(f32::MIN, f32::max);
        (least.floor() as i32).max(clip[axis][0])..(most.ceil() as i32).min(clip[axis][1])
    };
    // Two triangles that share an edge must not both draw the pixels on it.
    let owns = |a: [f32; 2], b: [f32; 2]| {
        let (x, y) = (
            (b[0] - a[0]) * whole.signum(),
            (b[1] - a[1]) * whole.signum(),
        );
        y < 0.0 || (y == 0.0 && x > 0.0)
    };
    let edges = [(at[1], at[2]), (at[2], at[0]), (at[0], at[1])];
    let colors = corners.map(|corner| corner.color.to_array());
    for y in range(1) {
        for x in range(0) {
            let point = [x as f32 + 0.5, y as f32 + 0.5];
            let part = edges.map(|(a, b)| side(a, b, point) / whole);
            let inside = part
                .iter()
                .zip(edges)
                .all(|(part, (a, b))| *part > 0.0 || (*part == 0.0 && owns(a, b)));
            if !inside {
                continue;
            }
            let mix =
                |values: [f32; 3]| values[0] * part[0] + values[1] * part[1] + values[2] * part[2];
            let texel = texture.sample(mix(corners.map(|c| c.uv.x)), mix(corners.map(|c| c.uv.y)));
            let color: [f32; 4] =
                std::array::from_fn(|i| mix(colors.map(|c| f32::from(c[i]))) * texel[i]);
            let place = (y as usize * width + x as usize) * 4;
            blend(&mut out[place..place + 4], color);
        }
    }
}

/// Puts a color with its alpha already in it on top of a pixel.
fn blend(pixel: &mut [u8], color: [f32; 4]) {
    let rest = 1.0 - color[3] / 255.0;
    for (to, from) in [(0, 2), (1, 1), (2, 0), (3, 3)] {
        pixel[to] = (color[from] + f32::from(pixel[to]) * rest)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
}

#[cfg(test)]
mod tests {
    use egui::{Color32, Context, Pos2, RawInput, vec2};

    use super::*;

    fn picture(scale: f32, draw: impl FnMut(&mut egui::Ui)) -> (Vec<u8>, usize) {
        let context = Context::default();
        wiz_ui::configure_product_local(&context, wiz_ui::Product::ShellWiz);
        context.set_pixels_per_point(scale);
        let mut raster = Raster::default();
        let size = vec2(40.0, 20.0);
        let input = || RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            ..RawInput::default()
        };
        let first = context.run_ui(input(), |_| {});
        raster.update(&first.textures_delta);
        let output = context.run_ui(input(), draw);
        raster.update(&output.textures_delta);
        let shapes = context.tessellate(output.shapes, scale);
        let pixels = [(size.x * scale) as usize, (size.y * scale) as usize];
        let mut out = vec![7; pixels[0] * pixels[1] * 4];
        raster.draw(&mut out, pixels, scale, &shapes);
        (out, pixels[0])
    }

    #[test]
    fn a_rectangle_fills_exactly_its_pixels() {
        for scale in [1.0, 2.0] {
            let area = Rect::from_min_size(egui::pos2(4.0, 3.0), vec2(10.0, 5.0));
            let color = Color32::from_rgb(10, 20, 30);
            let (out, width) = picture(scale, |ui| {
                ui.painter().rect_filled(area, 0.0, color);
            });
            let filled = out.chunks(4).filter(|p| **p == [30, 20, 10, 255]).count();
            let empty = out.chunks(4).filter(|p| **p == [0, 0, 0, 0]).count();
            assert_eq!(filled, (50.0 * scale * scale) as usize);
            assert_eq!(filled + empty, out.len() / 4, "no half pixels");
            let first = ((3.0 * scale) as usize * width + (4.0 * scale) as usize) * 4;
            assert_eq!(out[first..first + 4], [30, 20, 10, 255]);
        }
    }

    #[test]
    fn see_through_colors_mix_once() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(40.0, 20.0));
        let (out, _) = picture(1.0, |ui| {
            ui.painter().rect_filled(area, 0.0, Color32::WHITE);
            ui.painter()
                .rect_filled(area, 0.0, Color32::from_black_alpha(128));
        });
        // Where the two triangles meet, the color would otherwise be darker.
        let inner: Vec<_> = (2..18)
            .flat_map(|y| (2..38).map(move |x| (y * 40 + x) * 4))
            .collect();
        assert!(
            inner.iter().all(|at| out[*at] == out[inner[0]]),
            "one even gray"
        );
        assert!((125..=129).contains(&out[inner[0]]));
    }

    #[test]
    fn letters_are_drawn() {
        let (out, _) = picture(1.0, |ui| {
            ui.painter().text(
                egui::pos2(2.0, 2.0),
                egui::Align2::LEFT_TOP,
                "Wiz",
                egui::FontId::proportional(14.0),
                Color32::WHITE,
            );
        });
        let lit = out.chunks(4).filter(|p| p[3] > 100).count();
        assert!((20..250).contains(&lit), "{lit}");
    }
}
