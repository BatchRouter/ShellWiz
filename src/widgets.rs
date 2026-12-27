//! The widgets on the desktop. Each one is a file in `widgets` with its sizes,
//! how often it needs new data and its drawing.
#[path = "linux/widgets.rs"]
mod native;

mod board;
mod calendar;
pub mod cities;
mod clock;
mod editing;
mod layout;
mod load;
mod network;
mod notes;
pub mod photos;
mod place;
mod player;
mod sampler;
mod storage;
mod todo;
pub mod weather;
mod world;

pub use board::{Board, Screen};
pub use native::{ask_to_edit, counters, memory, replace};

use eframe::egui::{
    Align, Align2, Color32, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use wiz_ui::{Product, fonts};

/// How wide a card of medium size is.
const WIDTH: f32 = 244.;

fn colors() -> wiz_ui::Palette {
    wiz_ui::theme::current(Product::ShellWiz)
}

fn card(painter: &Painter, rect: Rect, lit: bool) {
    let (fill, line) = if wiz_ui::theme::look(painter.ctx()).contrast {
        (colors().bg, colors().line)
    } else {
        (colors().bg.gamma_multiply(0.9), crate::desktop::edge(lit))
    };
    let line = Stroke::new(1.0_f32, line);
    painter.rect(rect, 16, fill, line, StrokeKind::Inside);
}

/// Text that stays readable on any picture. Returns the space it uses.
fn on_picture(painter: &Painter, at: Pos2, align: Align2, text: &str, font: FontId) -> Rect {
    let dark = Color32::from_black_alpha(80);
    for offset in [vec2(0., 1.), vec2(1., 2.), vec2(-1., 2.), vec2(0., 3.)] {
        painter.text(at + offset, align, text, font.clone(), dark);
    }
    painter.text(at, align, text, font, Color32::WHITE)
}

/// The name at the left of a line in a card, and its value at the right.
fn line(painter: &Painter, card: Rect, y: f32, name: &str, value: &str) {
    let ctx = painter.ctx();
    let named = painter.text(
        pos2(card.left() + 17., card.top() + y),
        Align2::LEFT_CENTER,
        name,
        fonts::font(ctx, 13., fonts::HEADING),
        colors().text,
    );
    // A long value gets smaller and does not run into the name.
    let room = card.right() - 23. - named.right();
    let font = fonts::font(ctx, 12., fonts::REGULAR);
    let wide = painter.layout_no_wrap(value.to_owned(), font, colors().muted);
    let size = 12. * (room / wide.size().x).min(1.);
    painter.text(
        pos2(card.right() - 17., card.top() + y),
        Align2::RIGHT_CENTER,
        value,
        fonts::font(ctx, size, fonts::REGULAR),
        colors().muted,
    );
}

/// Text of one line that ends in dots when there is no room. `align` says which
/// point of the text is put at `at`.
fn short(
    painter: &Painter,
    at: Pos2,
    align: Align2,
    width: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width);
    let galley = painter.layout_job(job);
    painter.galley(align.anchor_size(at, galley.size()).min, galley, color);
}

/// Text in the middle of the area, over as many lines as it needs.
fn words(painter: &Painter, area: Rect, text: &str, size: f32, color: Color32) {
    let font = fonts::font(painter.ctx(), size, fonts::REGULAR);
    let mut job = LayoutJob::simple(text.to_owned(), font, color, area.width());
    job.halign = Align::Center;
    let galley = painter.layout_job(job);
    let top = area.center().y - galley.size().y / 2.;
    painter.galley(pos2(area.center().x, top), galley, color);
}

/// A small choice among a few, such as the unit of the temperature.
fn chip(ui: &mut eframe::egui::Ui, place: Rect, label: &str, chosen: bool) -> bool {
    use eframe::egui::{Sense, WidgetInfo, WidgetType};
    let response = ui.interact(place, ui.id().with(("chip", label)), Sense::click());
    response.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, label));
    let fill = if chosen {
        colors().accent
    } else if response.hovered() {
        colors().hover
    } else {
        colors().surface
    };
    ui.painter().rect_filled(place, 6, fill);
    let font = fonts::font(ui.ctx(), 12., fonts::HEADING);
    let ink = if chosen { colors().ink } else { colors().text };
    ui.painter()
        .text(place.center(), Align2::CENTER_CENTER, label, font, ink);
    response.clicked() && !chosen
}

/// Values from 0 to 1 over time, the newest at the right edge.
fn graph(painter: &Painter, area: Rect, values: &[f32], most: usize) {
    use eframe::egui::Shape;
    painter.rect_filled(area, 4, colors().surface.gamma_multiply(0.6));
    let step = area.width() / most.saturating_sub(1).max(1) as f32;
    let start = area.right() - step * values.len().saturating_sub(1) as f32;
    let at = |(index, value): (usize, &f32)| {
        let height = (area.height() - 4.) * value.clamp(0., 1.);
        pos2(start + step * index as f32, area.bottom() - 2. - height)
    };
    let points: Vec<_> = values.iter().enumerate().map(at).collect();
    if points.len() > 1 {
        let accent = colors().accent;
        for pair in points.windows(2) {
            let ground = |point: Pos2| pos2(point.x, area.bottom());
            painter.add(Shape::convex_polygon(
                vec![pair[0], pair[1], ground(pair[1]), ground(pair[0])],
                accent.gamma_multiply(0.2),
                Stroke::NONE,
            ));
        }
        painter.add(Shape::line(points, Stroke::new(1.5_f32, accent)));
    }
}

/// The size of a card in its three sizes.
fn of_size(size: layout::Size, [small, medium, large]: [Vec2; 3]) -> Vec2 {
    match size {
        layout::Size::Small => small,
        layout::Size::Medium => medium,
        layout::Size::Large => large,
    }
}
