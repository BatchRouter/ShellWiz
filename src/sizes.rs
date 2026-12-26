//! How large the text is and how much room is between things.
//!
//! The text is scaled where the fonts are, so that it also grows where a size
//! is written out, and not only where it follows egui's text styles.
use crate::model::{Appearance, Room, TextSize};
use eframe::egui::{Context, Id, Style, vec2};
use std::sync::Arc;
use wiz_ui::{CONTROL_HEIGHT, metrics};

#[cfg(target_os = "linux")]
#[path = "linux/text_size.rs"]
mod native;
#[cfg(not(target_os = "linux"))]
mod native {
    /// The system's size for text does not reach our windows here.
    pub fn system() -> f32 {
        1.
    }
}

impl TextSize {
    pub const fn factor(self) -> f32 {
        match self {
            Self::Small => 0.9,
            Self::Normal => 1.,
            Self::Large => 1.15,
            Self::Largest => 1.3,
        }
    }
}

impl Room {
    pub const fn factor(self) -> f32 {
        match self {
            Self::Compact => 0.85,
            Self::Normal => 1.,
            Self::Roomy => 1.25,
        }
    }
}

/// How much to scale our text for the choice, when the system's size for the
/// text of all apps already is part of the screen's scale. Asking for larger
/// text in both places gives the larger of the two, not both on top.
pub fn tweak(chosen: f32, system: f32) -> f32 {
    if chosen <= 1. {
        chosen
    } else {
        (chosen / system.max(1.)).max(1.)
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Now {
    text: f32,
    room: f32,
}

const USUAL: Now = Now { text: 1., room: 1. };

fn id() -> Id {
    Id::new("sizes")
}

fn now(ctx: &Context) -> Now {
    ctx.data(|data| data.get_temp(id())).unwrap_or(USUAL)
}

/// How much larger than usual our text is drawn.
pub fn text(ctx: &Context) -> f32 {
    now(ctx).text
}

/// How much more room than usual is between things.
pub fn room(ctx: &Context) -> f32 {
    now(ctx).room
}

/// Call once per frame. It only acts when a choice has changed.
pub fn follow(ctx: &Context, look: &Appearance) {
    let chosen = look.text_size.factor();
    // Only larger text can meet the system's own size.
    let system = if chosen > 1. { native::system() } else { 1. };
    apply(ctx, tweak(chosen, system), look.room.factor());
}

fn apply(ctx: &Context, text: f32, room: f32) {
    let new = Now { text, room };
    let old = now(ctx);
    if new == old {
        return;
    }
    if new.text != old.text {
        let mut fonts = ctx.fonts(|fonts| fonts.definitions().clone());
        for data in fonts.font_data.values_mut() {
            Arc::make_mut(data).tweak.scale *= new.text / old.text;
        }
        ctx.set_fonts(fonts);
    }
    ctx.global_style_mut(|style| space(style, new.room));
    ctx.data_mut(|data| data.insert_temp(id(), new));
    ctx.request_repaint();
}

/// What egui lays out by itself. The numbers are those of the shared style.
fn space(style: &mut Style, room: f32) {
    let spacing = &mut style.spacing;
    spacing.item_spacing = vec2(metrics::GAP, (metrics::GAP * room).round());
    spacing.button_padding = vec2(metrics::ACTION_PADDING, (7. * room).round());
    spacing.interact_size.y = (CONTROL_HEIGHT * room).round();
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{RawInput, TextStyle, WidgetText};

    #[test]
    fn the_system_size_and_ours_do_not_add_up() {
        // The system has 125 % already, so "large" adds nothing to it.
        assert_eq!(tweak(1.15, 1.25), 1.);
        assert!((tweak(1.3, 1.25) * 1.25 - 1.3).abs() < 1e-5);
        assert_eq!(tweak(1.3, 1.), 1.3);
        assert_eq!(tweak(1., 1.5), 1.);
        // Smaller than the system's size is a wish of its own.
        assert_eq!(tweak(0.9, 1.5), 0.9);
    }

    fn measure(ctx: &Context) -> (f32, f32) {
        let mut size = (0., 0.);
        let _ = ctx.run_ui(RawInput::default(), |ui| {
            let galley = WidgetText::from("Text of some length").into_galley(
                ui,
                None,
                f32::INFINITY,
                TextStyle::Body,
            );
            size = (galley.size().x, ui.spacing().interact_size.y);
        });
        size
    }

    #[test]
    fn text_and_room_change_at_once_and_go_back() {
        let ctx = Context::default();
        wiz_ui::configure_product_local(&ctx, wiz_ui::Product::ShellWiz);
        let usual = measure(&ctx);
        apply(&ctx, 1.3, 1.25);
        let large = measure(&ctx);
        assert!(
            (large.0 / usual.0 - 1.3).abs() < 0.05,
            "{large:?} {usual:?}"
        );
        assert_eq!(large.1, 40.);
        apply(&ctx, 1., 1.);
        let back = measure(&ctx);
        assert!((back.0 - usual.0).abs() < 0.5);
        assert_eq!(back.1, usual.1);
    }
}
