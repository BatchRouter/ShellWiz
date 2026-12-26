//! Pictures of our own, drawn by code at the size of each display.
pub mod choice;
#[cfg(test)]
mod tests;

use eframe::egui::{self, Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, pos2, vec2};
use shellwiz_pictures::render;
pub use shellwiz_pictures::{Kind, Rgb, Tint};

/// Left, top, width and height of a display, in pixels.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Screen(pub i32, pub i32, pub u32, pub u32);

/// Textures, each on the display it was drawn for.
pub type Screens<T> = Vec<(Screen, T)>;

/// Takes a while, so never in a frame.
pub fn draw(kind: Kind, tint: Tint, width: u32, height: u32) -> ColorImage {
    let size = [width as usize, height as usize];
    ColorImage::from_rgb(size, &render(kind, tint, size[0], size[1]))
}

/// A small one for a list. It is drawn at twice the size, because thin lines
/// break up when there is less than a pixel for them.
pub fn preview(kind: Kind, tint: Tint, width: u32, height: u32) -> ColorImage {
    let (across, down) = (width as usize, height as usize);
    let large = render(kind, tint, across * 2, down * 2);
    let at = |x: usize, y: usize, part: usize| u32::from(large[(y * across * 2 + x) * 3 + part]);
    let mut small = Vec::with_capacity(across * down * 3);
    for y in 0..down {
        for x in 0..across {
            for part in 0..3 {
                let (x, y) = (x * 2, y * 2);
                let sum = at(x, y, part)
                    + at(x + 1, y, part)
                    + at(x, y + 1, part)
                    + at(x + 1, y + 1, part);
                small.push((sum / 4) as u8);
            }
        }
    }
    ColorImage::from_rgb([across, down], &small)
}

/// The painting that is there when nothing was chosen. `color` gives it the
/// colors of one of the three that can be picked.
pub fn painting(width: usize, height: usize, color: impl Fn(Rgb) -> Rgb + Sync) -> ColorImage {
    ColorImage::from_rgb(
        [width, height],
        &shellwiz_pictures::painting(width, height, &color),
    )
}

/// The colors of this look, with the accent of the chosen theme when nobody
/// chose a color of their own.
pub fn tint_of(look: wiz_ui::Look, chosen: Option<wiz_ui::Product>) -> Tint {
    let theme = chosen.unwrap_or(wiz_ui::Product::ShellWiz).palette();
    let [r, g, b, _] = look.accent.unwrap_or(theme.accent).to_array();
    Tint {
        accent: [r, g, b],
        light: look.light,
        contrast: look.contrast,
    }
}

/// The same from the files that all Wiz apps read, for a thread that has
/// nothing on the screen.
#[cfg(target_os = "linux")]
pub fn saved_tint() -> Tint {
    let chosen = wiz_ui::theme::read().ok().flatten();
    tint_of(wiz_ui::theme::read_look().unwrap_or_default(), chosen)
}

/// What the app draws with now.
pub fn tint_now(ctx: &egui::Context) -> Tint {
    tint_of(wiz_ui::theme::look(ctx), wiz_ui::theme::selected(ctx))
}

/// `corner` is where the left and topmost display begins, `origin` is that
/// place in pixels.
pub fn show(
    painter: &Painter,
    corner: Pos2,
    origin: (i32, i32),
    pictures: &Screens<TextureHandle>,
    opacity: f32,
) {
    let scale = painter.pixels_per_point();
    for (Screen(left, top, width, height), texture) in pictures {
        let at = corner + vec2((left - origin.0) as f32, (top - origin.1) as f32) / scale;
        painter.image(
            texture.id(),
            Rect::from_min_size(at, vec2(*width as f32, *height as f32) / scale),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE.gamma_multiply(opacity),
        );
    }
}

/// Draws the picture once for each size that the displays have.
pub fn draw_screens(kind: Kind, tint: Tint, screens: &[Screen]) -> Screens<ColorImage> {
    let mut made: Screens<ColorImage> = Vec::with_capacity(screens.len());
    for &screen in screens {
        let Screen(_, _, width, height) = screen;
        let same = made
            .iter()
            .find(|(of, _)| (of.2, of.3) == (width, height))
            .map(|(_, picture)| picture.clone());
        made.push((
            screen,
            same.unwrap_or_else(|| draw(kind, tint, width, height)),
        ));
    }
    made
}
