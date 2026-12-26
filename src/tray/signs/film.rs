//! The sign of a recording: a dot and the time that passed, on every taskbar.
//! A click ends the recording. It draws once a second and nothing more.

use super::colors;
use crate::{bar_edge::Dock, record};
use eframe::egui::{Align2, Context, FontId, Rect, Sense, Ui, WidgetInfo, WidgetType, pos2, vec2};
use std::time::Duration;

const LONG: f32 = 68.;
const TALL: f32 = 40.;

pub fn watch(ctx: &Context) {
    let ctx = ctx.clone();
    record::watch(move || ctx.request_repaint());
}

/// The room along the bar, which is none while nothing records.
pub fn width(dock: Dock) -> f32 {
    match record::recording() {
        None => 0.,
        Some(_) if dock.vertical() => TALL,
        Some(_) => LONG,
    }
}

/// Draws it so that it ends at `end` along the bar.
pub fn show(ui: &mut Ui, dock: Dock, end: f32, middle: f32) {
    let Some(passed) = record::recording() else {
        return;
    };
    let vertical = dock.vertical();
    let rect = if vertical {
        Rect::from_min_size(pos2(middle - 17., end - TALL), vec2(34., TALL - 2.))
    } else {
        Rect::from_min_size(pos2(end - LONG, middle - 17.), vec2(LONG - 2., 34.))
    };
    let response = ui.interact(rect, ui.id().with("recording"), Sense::click());
    let text = record::time_text(passed);
    let label = "Stop recording";
    response
        .widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, format!("{label}, {text}")));
    let warning = colors().warning;
    let painter = ui.painter();
    if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 7., colors().surface);
    }
    let (dot, at, anchor, size) = if vertical {
        let dot = rect.center_top() + vec2(0., 11.);
        let at = rect.center_bottom() - vec2(0., 10.);
        (dot, at, Align2::CENTER_CENTER, 11.)
    } else {
        let dot = rect.left_center() + vec2(11., 0.);
        (dot, dot + vec2(10., 0.), Align2::LEFT_CENTER, 13.)
    };
    painter.circle_filled(dot, 5., warning);
    painter.text(at, anchor, &text, FontId::proportional(size), warning);
    // Only when the next second begins.
    let next = 1000 - u64::from(passed.subsec_millis());
    ui.ctx().request_repaint_after(Duration::from_millis(next));
    if dock.tip(response, label.to_owned()).clicked() {
        record::stop();
    }
}
