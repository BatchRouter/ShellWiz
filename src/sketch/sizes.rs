//! The drawings for the size of the text and the room between things.
use eframe::egui::{Align2, Color32, FontId, Painter, Rect, pos2, vec2};
use wiz_ui::Palette;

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
