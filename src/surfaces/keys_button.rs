//! The button of the taskbar that shows the keys on the screen.
use super::*;
use wiz_ui::icons::{self, Icon};

/// How much of the bar it takes.
pub(super) const LENGTH: f32 = 36.;

/// Draws it so that it ends at `end` along the bar, with its middle at
/// `middle` across it.
pub(super) fn show(ui: &mut Ui, dock: Dock, end: f32, middle: f32) -> Option<Action> {
    let along = end - LENGTH / 2.;
    let center = if dock.vertical() {
        pos2(middle, along)
    } else {
        pos2(along, middle)
    };
    let place = Rect::from_center_size(center, vec2(LENGTH - 2., 34.));
    let response = control(ui, place, "keys button", "On-screen keyboard");
    let colors = wiz_ui::palette(ui.ctx());
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(place, 7., colors.surface);
    }
    let mark = Rect::from_center_size(center, vec2(18., 18.));
    icons::paint(ui.painter(), mark, Icon::Keyboard, colors.text, colors.text);
    let response = dock.tip(response, "On-screen keyboard");
    response.clicked().then_some(Action::ScreenKeys)
}
