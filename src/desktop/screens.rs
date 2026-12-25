//! The displays where they are in the window that covers them all.
use crate::{displays::Display, model::Model, native, widgets::Screen};
use eframe::egui::{self, Rect, vec2};

/// Each display above its taskbar. `bounds` stands in without an answer.
pub(crate) fn screens(
    ctx: &egui::Context,
    displays: &[Display],
    bounds: Rect,
    model: &Model,
) -> Vec<Screen> {
    let px = ctx.pixels_per_point();
    let whole = native::virtual_screen();
    let zero = ctx.content_rect().min - vec2(whole.left as f32, whole.top as f32) / px;
    let bar = model.appearance.bar_size.measures().height * native::dpi() / px;
    let mut screens: Vec<_> = displays
        .iter()
        .map(|display| {
            let at = display.bounds;
            let corner = |x: i32, y: i32| zero + vec2(x as f32, y as f32) / px;
            let mut area = Rect::from_min_max(corner(at.left, at.top), corner(at.right, at.bottom));
            area.max.y -= bar;
            Screen {
                name: display.device.clone(),
                area,
                primary: display.primary,
            }
        })
        .collect();
    // There is always a main display, also without an answer.
    if !screens.iter().any(|screen| screen.primary) {
        match screens.first_mut() {
            Some(screen) => screen.primary = true,
            None => screens.push(Screen {
                name: String::new(),
                area: bounds,
                primary: true,
            }),
        }
    }
    screens
}
