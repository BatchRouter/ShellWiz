//! The time and the date, straight on the picture.
use super::{layout::Size, *};
use eframe::egui::Context;

fn factor(size: Size, display: f32) -> f32 {
    let base = (display / 1410.).clamp(0.82, 1.35);
    base * match size {
        Size::Small => 0.6,
        Size::Medium => 1.,
        Size::Large => 1.35,
    }
}

fn fonts_of(ctx: &Context, factor: f32) -> [FontId; 2] {
    [64., 18.].map(|size| fonts::font(ctx, size * factor, fonts::LABEL))
}

/// Where the date starts, below the top of the time.
fn date_at(ctx: &Context, factor: f32) -> f32 {
    let [time, _] = fonts_of(ctx, factor);
    ctx.fonts_mut(|fonts| fonts.row_height(&time)) - 2.
}

pub fn measure(painter: &Painter, size: Size, display: f32, time: &str, date: &str) -> Vec2 {
    let factor = factor(size, display);
    let [large, small] = fonts_of(painter.ctx(), factor);
    let width = |text: &str, font: FontId| {
        painter
            .layout_no_wrap(text.to_owned(), font, Color32::WHITE)
            .size()
    };
    let time = width(time, large);
    let date = width(date, small);
    vec2(
        time.x.max(date.x),
        time.y.max(date_at(painter.ctx(), factor) + date.y),
    )
}

/// The text keeps to the right edge, so it does not wander as the time changes.
pub fn show(painter: &Painter, rect: Rect, size: Size, display: f32, time: &str, date: &str) {
    let factor = factor(size, display);
    let [large, small] = fonts_of(painter.ctx(), factor);
    let corner = rect.right_top();
    on_picture(painter, corner, Align2::RIGHT_TOP, time, large);
    let below = corner + vec2(0., date_at(painter.ctx(), factor));
    on_picture(painter, below, Align2::RIGHT_TOP, date, small);
}
