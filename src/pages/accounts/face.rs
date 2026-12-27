//! The round picture of an account.
use eframe::egui::{Align2, Color32, Image, Sense, TextureHandle, Ui, vec2};
use wiz_ui::fonts;

/// Without a picture, the first letter of the name stands in.
pub fn face(ui: &mut Ui, picture: Option<&TextureHandle>, name: &str) {
    let size = vec2(32., 32.);
    if let Some(picture) = picture {
        ui.add(
            Image::new(picture)
                .fit_to_exact_size(size)
                .corner_radius(16),
        );
        return;
    }
    let (place, _) = ui.allocate_exact_size(size, Sense::hover());
    let colors = wiz_ui::palette(ui.ctx());
    ui.painter()
        .circle_filled(place.center(), 16., colors.accent);
    ui.painter().text(
        place.center(),
        Align2::CENTER_CENTER,
        letter(name),
        fonts::font(ui.ctx(), 15., fonts::HEADING),
        if light(colors.accent) {
            Color32::BLACK
        } else {
            Color32::WHITE
        },
    );
}

fn letter(name: &str) -> String {
    let first = name.chars().find(|letter| letter.is_alphanumeric());
    first.unwrap_or('?').to_uppercase().collect()
}

/// Whether black can be read better on it than white.
fn light(color: Color32) -> bool {
    let [red, green, blue, _] = eframe::egui::Rgba::from(color).to_array();
    0.2126 * red + 0.7152 * green + 0.0722 * blue > 0.179
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_shown_by_its_first_letter() {
        assert_eq!(letter("åsa"), "Å");
        assert_eq!(letter(" (ada)"), "A");
        assert_eq!(letter(""), "?");
    }
}
