//! Letters for a picture, made with the fonts of the windows.

use super::super::marks::Mark;
use eframe::egui::{self, Color32, FontId};

/// `size` is the height of the letters in pixels of the picture.
pub fn mark(ctx: &egui::Context, at: [i32; 2], text: &str, size: f32) -> Option<Mark> {
    if text.trim().is_empty() {
        return None;
    }
    let scale = ctx.pixels_per_point();
    let font = FontId::proportional(size / scale);
    let (galley, atlas) = ctx.fonts_mut(|fonts| {
        let galley = fonts.layout_no_wrap(text.to_owned(), font, Color32::WHITE);
        (galley, fonts.image())
    });
    let pixels = galley.size() * scale;
    let [width, height] = [pixels.x, pixels.y].map(|side| side.ceil() as usize + 4);
    let mut cover = vec![0; width * height];
    for row in &galley.rows {
        for glyph in &row.glyphs {
            let uv = glyph.uv_rect;
            let corner = (row.pos + glyph.pos.to_vec2() + uv.offset) * scale;
            for y in uv.min[1]..uv.max[1] {
                for x in uv.min[0]..uv.max[0] {
                    let to = [
                        corner.x.round() as isize + (x - uv.min[0]) as isize + 2,
                        corner.y.round() as isize + (y - uv.min[1]) as isize + 2,
                    ];
                    let inside =
                        |to: isize, side: usize| usize::try_from(to).ok().filter(|to| *to < side);
                    let (Some(left), Some(top)) = (inside(to[0], width), inside(to[1], height))
                    else {
                        continue;
                    };
                    let from = usize::from(y) * atlas.size[0] + usize::from(x);
                    if let Some(color) = atlas.pixels.get(from) {
                        cover[top * width + left] = color.a();
                    }
                }
            }
        }
    }
    Some(Mark::Text {
        at: [at[0] - 2, at[1] - 2],
        width,
        cover,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_leave_dots() {
        let ctx = egui::Context::default();
        // Fonts are there after the first pass.
        let _ = ctx.run_ui(egui::RawInput::default(), |_| {});
        assert_eq!(mark(&ctx, [0, 0], "  ", 20.), None);
        let Some(Mark::Text { width, cover, .. }) = mark(&ctx, [5, 5], "Hi", 20.) else {
            panic!("no letters");
        };
        assert_eq!(cover.len() % width, 0);
        assert!(cover.iter().any(|dot| *dot > 200));
    }
}
