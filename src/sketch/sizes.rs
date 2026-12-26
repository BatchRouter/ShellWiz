//! The drawings for the size of the text, the room between things and the
//! edges of windows.
use eframe::egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Rect, Stroke, StrokeKind, pos2, vec2,
};
use wiz_ui::{Frame, Palette};

/// Two letters as large as the choice makes them.
pub fn letters(painter: &Painter, place: Rect, factor: f32, color: Color32) {
    let font = FontId::proportional(24. * factor);
    painter.text(place.center(), Align2::CENTER_CENTER, "Aa", font, color);
}

/// Rows of a list, as close to each other as the choice puts them.
pub fn rows(painter: &Painter, place: Rect, factor: f32, colors: Palette) {
    let pitch = place.height() * 0.24 * factor;
    let top = place.center().y - pitch;
    let left = place.left() + place.width() * 0.14;
    for row in 0..3 {
        let middle = top + row as f32 * pitch;
        painter.circle_filled(pos2(left, middle), 3.5, colors.accent);
        let line = Rect::from_min_size(
            pos2(left + 9., middle - 2.5),
            vec2(place.width() * 0.58, 5.),
        );
        painter.rect_filled(line, 2., colors.muted);
    }
}

/// A window whose corners and line are as large as on a real one.
pub fn window(painter: &Painter, place: Rect, frame: Frame, colors: Palette) {
    let window = place.shrink2(place.size() * vec2(0.16, 0.14));
    let radius = CornerRadius::same(frame.corners.radius());
    let mut header = window;
    header.max.y = window.top() + window.height() * 0.3;
    painter.rect_filled(window, radius, colors.panel);
    let top = CornerRadius {
        sw: 0,
        se: 0,
        ..radius
    };
    painter.rect_filled(header, top, colors.bg);
    painter.hline(
        window.x_range(),
        header.bottom(),
        Stroke::new(1.0_f32, colors.line),
    );
    let line = Stroke::new(frame.line.width(), wiz_ui::window::outline(&colors, true));
    painter.rect_stroke(window, radius, line, StrokeKind::Inside);
}
