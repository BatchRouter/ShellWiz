//! Small drawing helpers shared by the taskbar and Start.
use super::*;
pub(super) fn labeled_control(
    ui: &Ui,
    rect: Rect,
    id: impl Hash,
    label: &str,
    symbol: Icon,
    framed: bool,
) -> Response {
    let response = control(ui, rect, id, label);
    let painter = ui.painter();
    if framed {
        panel(
            painter,
            rect,
            7.0,
            if response.hovered() {
                colors().hover
            } else {
                colors().surface
            },
            colors().line,
        );
        focus_ring(painter, rect, &response);
    } else {
        quiet_background(painter, rect, &response);
    }
    icon(
        painter,
        pos2(rect.left() + 15.0, rect.center().y),
        16.0,
        symbol,
        colors().accent,
    );
    text(
        painter,
        rect.left_center() + vec2(28.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        12.0,
        fonts::LABEL,
        colors().text,
    );
    response
}

pub(super) fn icon_control(
    ui: &Ui,
    rect: Rect,
    id: impl Hash,
    label: &str,
    symbol: Icon,
    color: Color32,
) -> Response {
    let response = control(ui, rect, id, label);
    quiet_background(ui.painter(), rect, &response);
    icon(
        ui.painter(),
        rect.center(),
        17.0,
        symbol,
        if response.hovered() {
            colors().text
        } else {
            color
        },
    );
    response.on_hover_text(label)
}

pub(super) fn control(ui: &Ui, rect: Rect, id: impl Hash, label: &str) -> Response {
    control_with_sense(ui, rect, id, label, Sense::click())
}

pub(super) fn control_with_sense(
    ui: &Ui,
    rect: Rect,
    id: impl Hash,
    label: &str,
    sense: Sense,
) -> Response {
    let response = ui.interact(rect, ui.make_persistent_id(id), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response
}

pub(super) fn quiet_background(painter: &Painter, rect: Rect, response: &Response) {
    let shown = hover(response);
    if shown > 0.0 {
        painter.rect_filled(rect, 6.0, colors().hover.gamma_multiply(shown));
    }
    focus_ring(painter, rect, response);
}

/// How far the highlight under the pointer has come in, from 0 to 1.
pub(super) fn hover(response: &Response) -> f32 {
    response
        .ctx
        .animate_bool(response.id.with("hover"), response.hovered())
}

pub(super) fn focus_ring(painter: &Painter, rect: Rect, response: &Response) {
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            7.0,
            Stroke::new(1.0_f32, colors().accent),
            StrokeKind::Inside,
        );
    }
}

pub(super) fn text(
    painter: &Painter,
    position: Pos2,
    align: Align2,
    value: &str,
    size: f32,
    weight: f32,
    color: Color32,
) {
    painter.text(
        position,
        align,
        value,
        fonts::font(painter.ctx(), size, weight),
        color,
    );
}

pub(super) fn clipped_text(
    painter: &Painter,
    rect: Rect,
    value: &str,
    size: f32,
    weight: f32,
    color: Color32,
    align: Align,
) -> bool {
    if rect.width() <= 0.0 {
        return true;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        value.to_owned(),
        fonts::font(painter.ctx(), size, weight),
        color,
    );
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = painter.layout_job(job);
    let cut = galley.elided;
    let x = match align {
        Align::Min => rect.left(),
        Align::Center => rect.center().x - galley.size().x * 0.5,
        Align::Max => rect.right() - galley.size().x,
    };
    let origin = pos2(x, rect.center().y - galley.size().y * 0.5);
    painter.with_clip_rect(rect).galley(origin, galley, color);
    cut
}

pub(super) fn panel(painter: &Painter, rect: Rect, radius: f32, fill: Color32, outline: Color32) {
    painter.rect(
        rect,
        radius,
        fill,
        Stroke::new(1.0_f32, outline),
        StrokeKind::Inside,
    );
}

pub(super) fn icon(painter: &Painter, center: Pos2, size: f32, symbol: Icon, color: Color32) {
    icons::paint(painter, square(center, size), symbol, color, color);
}

pub(super) fn rule(painter: &Painter, x: f32, top: f32, bottom: f32) {
    painter.line_segment(
        [pos2(x, top), pos2(x, bottom)],
        Stroke::new(1.0_f32, colors().line),
    );
}

pub(super) fn square(center: Pos2, size: f32) -> Rect {
    Rect::from_center_size(center, Vec2::splat(size))
}

pub(super) fn at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
