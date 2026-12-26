//! Depth: the picture on the desktop shines softly through the taskbar and its
//! panels, and panels throw a soft shadow.
//!
//! What shines through is a small copy of the picture and never what other
//! windows show. It is mixed into the color of the panel once, only as far as
//! text on it stays easy to read, so drawing it costs no more than a color.
pub mod soft;

use eframe::egui::{
    Color32, ColorImage, Context, CornerRadius, Painter, Pos2, Rect, Shadow, Shape, Stroke,
    StrokeKind, TextureHandle, TextureOptions, epaint::RectShape, pos2,
};
use soft::{HEIGHT, Soft, WIDTH};
use std::cell::RefCell;
use wiz_ui::{Look, palette::contrast, watch::Files};

/// How far a shadow reaches around a panel.
pub const REACH: f32 = 28.;
/// How much of a panel's color comes from the picture.
const DARK: f32 = 0.34;
const LIGHT: f32 = 0.42;
/// Text in the quiet color and in the accent has this much contrast at least.
const READABLE: f32 = 4.5;
/// Colors of panels that are kept. While somebody pulls at a color, each
/// frame has a new one.
const KEPT: usize = 6;

#[derive(Default)]
struct Behind {
    files: Option<Files>,
    displays: Vec<Soft>,
    look: Option<Look>,
    /// By the place in `displays` and the color of the panel.
    mixed: Vec<(usize, Color32, TextureHandle)>,
    /// A panel that still fades out may use one of the last ones.
    last: Vec<(usize, Color32, TextureHandle)>,
    /// Where the window that is drawn stands, in pixels of the whole desktop,
    /// and how many of them a point has.
    corner: Pos2,
    scale: f32,
}

thread_local! {
    static BEHIND: RefCell<Behind> = RefCell::default();
}

/// Call once per frame, before anything is drawn. `corner` is where the window
/// stands, in pixels of the whole desktop. `scale` is how many a point has.
pub fn follow(ctx: &Context, on: bool, corner: Pos2, scale: f32) {
    BEHIND.with_borrow_mut(|behind| {
        let look = wiz_ui::theme::look(ctx);
        if !on || look.contrast {
            *behind = Behind::default();
            return;
        }
        (behind.corner, behind.scale) = (corner, scale);
        let first = behind.files.is_none();
        let Some(file) = soft::file() else { return };
        let files = behind
            .files
            .get_or_insert_with(|| Files::new(ctx, vec![file]));
        if files.changed() || first {
            behind.displays = soft::read();
            behind.forget();
        }
        if behind.look.replace(look) != Some(look) {
            behind.forget();
        }
    });
}

/// Draws a window of its own, such as the one for switching windows, that
/// stands at `corner`.
#[cfg(target_os = "linux")]
pub fn elsewhere<T>(corner: Pos2, draw: impl FnOnce() -> T) -> T {
    let stand = |at| BEHIND.with_borrow_mut(|behind| std::mem::replace(&mut behind.corner, at));
    let before = stand(corner);
    let drawn = draw();
    stand(before);
    drawn
}

impl Behind {
    fn forget(&mut self) {
        if !self.mixed.is_empty() {
            self.last = std::mem::take(&mut self.mixed);
        }
    }

    /// The colors for a panel, and the part of them that lies behind `rect`.
    fn part(&mut self, ctx: &Context, rect: Rect, color: Color32) -> Option<(TextureHandle, Rect)> {
        let on_desktop = (rect * self.scale).translate(self.corner.to_vec2());
        let (at, display) = self
            .displays
            .iter()
            .enumerate()
            .find(|(_, display)| display.area.contains(on_desktop.center()))?;
        let area = display.area;
        let kept = self
            .mixed
            .iter()
            .find(|(of, own, _)| (*of, *own) == (at, color));
        let texture = if let Some((.., texture)) = kept {
            texture.clone()
        } else {
            let palette = wiz_ui::palette(ctx);
            let light = wiz_ui::theme::look(ctx).light;
            let inks = [palette.muted, palette.accent];
            let picture = mix(&display.colors, color, inks, light);
            let texture = ctx.load_texture("behind", picture, TextureOptions::LINEAR);
            if self.mixed.len() == KEPT {
                self.mixed.drain(..1);
            }
            self.mixed.push((at, color, texture.clone()));
            texture
        };
        let on_picture = |point: Pos2| {
            let along = (point - area.min) / area.size();
            pos2(along.x, along.y)
        };
        let part = Rect::from_min_max(on_picture(on_desktop.min), on_picture(on_desktop.max));
        Some((texture, part))
    }
}

/// The picture mixed into the color of a panel. Where text in one of the `inks`
/// would be hard to read, less of the picture is taken.
fn mix(colors: &[u8], panel: Color32, inks: [Color32; 2], light: bool) -> ColorImage {
    let most = if light { LIGHT } else { DARK };
    // What is not readable without the picture is not made worse.
    let wanted = inks.map(|ink| (ink, contrast(ink, panel).min(READABLE)));
    let readable = |mixed| {
        let mut inks = wanted.iter();
        inks.all(|(ink, least)| contrast(*ink, mixed) >= *least)
    };
    let pixels = colors.as_chunks().0.iter().map(|&[r, g, b]| {
        let behind = Color32::from_rgb(r, g, b);
        let mixed = |part: f32| panel.lerp_to_gamma(behind, most * part);
        if readable(mixed(1.)) {
            return mixed(1.);
        }
        // Halfway again and again, so that no steps are seen between points.
        let (mut good, mut bad) = (0., 1.);
        for _ in 0..7 {
            let middle = (good + bad) / 2.;
            if readable(mixed(middle)) {
                good = middle;
            } else {
                bad = middle;
            }
        }
        mixed(good)
    });
    ColorImage::new([WIDTH, HEIGHT], pixels.collect())
}

/// The background of a panel. Plain where no picture is known.
pub fn background(
    ctx: &Context,
    rect: Rect,
    rounding: impl Into<CornerRadius>,
    color: Color32,
) -> Shape {
    let rounding = rounding.into();
    let part = BEHIND.with_borrow_mut(|behind| behind.part(ctx, rect, color));
    match part {
        Some((texture, part)) => RectShape::filled(rect, rounding, Color32::WHITE)
            .with_texture(texture.id(), part)
            .into(),
        None => RectShape::filled(rect, rounding, color).into(),
    }
}

pub fn fill(painter: &Painter, rect: Rect, rounding: impl Into<CornerRadius>, color: Color32) {
    painter.add(background(painter.ctx(), rect, rounding, color));
}

/// The background of a panel with its thin edge.
pub fn panel(
    painter: &Painter,
    rect: Rect,
    rounding: impl Into<CornerRadius>,
    color: Color32,
    line: Color32,
) {
    let rounding = rounding.into();
    fill(painter, rect, rounding, color);
    let line = Stroke::new(1.0_f32, line);
    painter.rect_stroke(rect, rounding, line, StrokeKind::Inside);
}

/// Soft and a little lower than the panel, as if the light came from above.
pub fn shadow(painter: &Painter, rect: Rect, rounding: impl Into<CornerRadius>) {
    let light = wiz_ui::theme::look(painter.ctx()).light;
    let shadow = Shadow {
        offset: [0, 6],
        blur: 22,
        spread: 0,
        color: Color32::from_black_alpha(if light { 60 } else { 110 }),
    };
    painter.add(shadow.as_shape(rect, rounding));
}

#[cfg(test)]
mod tests;
