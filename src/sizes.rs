//! How large the text is and how much room is between things, also for a
//! finger.
//!
//! The text is scaled where the fonts are, so that it also grows where a size
//! is written out, and not only where it follows egui's text styles.
use crate::model::{Appearance, Room, TextSize, TouchTargets};
use eframe::egui::{Context, Event, Id, Style, style::ScrollStyle, vec2};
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
    /// Targets are large enough for a finger.
    touch: bool,
}

const USUAL: Now = Now {
    text: 1.,
    room: 1.,
    touch: false,
};

/// Nothing that a finger is meant to hit is lower than this.
pub const TOUCH_TARGET: f32 = 40.;

/// Whether the last input came from a finger. A finger also arrives as the
/// pointer, in the same frame, so a touch counts first.
fn last_was_finger(events: &[Event], before: bool) -> bool {
    let touched = |event: &Event| matches!(event, Event::Touch { .. });
    let pointed = |event: &Event| {
        matches!(
            event,
            Event::PointerMoved(_) | Event::PointerButton { .. } | Event::MouseWheel { .. }
        )
    };
    if events.iter().any(touched) {
        true
    } else {
        before && !events.iter().any(pointed)
    }
}

/// The room of the person's choice, or more where a finger needs it.
fn room_for(chosen: f32, touch: bool) -> f32 {
    if touch {
        chosen.max(TOUCH_TARGET / CONTROL_HEIGHT)
    } else {
        chosen
    }
}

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

/// Whether targets are large enough for a finger right now.
pub fn touch(ctx: &Context) -> bool {
    now(ctx).touch
}

/// Call once per frame. It only acts when something has changed.
pub fn follow(ctx: &Context, look: &Appearance) {
    let chosen = look.text_size.factor();
    // Only larger text can meet the system's own size.
    let system = if chosen > 1. { native::system() } else { 1. };
    let finger_id = id().with("finger");
    let before = ctx.data(|data| data.get_temp(finger_id)).unwrap_or(false);
    let (finger, held) = ctx.input(|input| {
        (
            last_was_finger(&input.events, before),
            input.any_touches() || input.pointer.any_down(),
        )
    });
    ctx.data_mut(|data| data.insert_temp(finger_id, finger));
    let wanted = match look.touch {
        TouchTargets::Automatic => finger,
        TouchTargets::Always => true,
        TouchTargets::Never => false,
    };
    // Not while something is held: it would move away from under the finger.
    let touch = if held { now(ctx).touch } else { wanted };
    let room = room_for(look.room.factor(), touch);
    apply(
        ctx,
        Now {
            text: tweak(chosen, system),
            room,
            touch,
        },
    );
}

fn apply(ctx: &Context, new: Now) {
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
    ctx.global_style_mut(|style| space(style, new));
    ctx.data_mut(|data| data.insert_temp(id(), new));
    ctx.request_repaint();
}

/// What egui lays out by itself. The numbers are those of the shared style.
fn space(style: &mut Style, now: Now) {
    let room = now.room;
    let spacing = &mut style.spacing;
    spacing.scroll.handle_min_length = if now.touch {
        TOUCH_TARGET
    } else {
        ScrollStyle::default().handle_min_length
    };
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
    fn a_touch_counts_until_the_mouse_is_used() {
        use eframe::egui::{Pos2, TouchDeviceId, TouchId, TouchPhase};
        let touch = Event::Touch {
            device_id: TouchDeviceId(1),
            id: TouchId(1),
            phase: TouchPhase::Start,
            pos: Pos2::ZERO,
            force: None,
        };
        let moved = Event::PointerMoved(Pos2::ZERO);
        // The pointer that comes along with a finger is not a mouse.
        assert!(last_was_finger(&[moved.clone(), touch], false));
        assert!(!last_was_finger(&[moved], true));
        assert!(last_was_finger(&[], true));
        assert!(last_was_finger(&[Event::Text("a".into())], true));
        assert!(!last_was_finger(&[], false));
    }

    #[test]
    fn a_finger_gets_more_room_and_never_less() {
        assert_eq!(room_for(1., true) * CONTROL_HEIGHT, TOUCH_TARGET);
        assert_eq!(room_for(0.85, true) * CONTROL_HEIGHT, TOUCH_TARGET);
        assert_eq!(room_for(1.5, true), 1.5);
        assert_eq!(room_for(0.85, false), 0.85);
    }

    #[test]
    fn always_and_never_need_no_finger() {
        let mut look = Appearance::default();
        let usual = ScrollStyle::default().handle_min_length;
        let ctx = Context::default();
        wiz_ui::configure_product_local(&ctx, wiz_ui::Product::ShellWiz);
        for (choice, high, handle) in [
            (TouchTargets::Always, TOUCH_TARGET, TOUCH_TARGET),
            (TouchTargets::Never, CONTROL_HEIGHT, usual),
            (TouchTargets::Automatic, CONTROL_HEIGHT, usual),
        ] {
            look.touch = choice;
            let _ = ctx.run_ui(RawInput::default(), |ui| follow(ui.ctx(), &look));
            assert_eq!(measure(&ctx).1, high, "{choice:?}");
            let style = ctx.global_style();
            assert_eq!(style.spacing.scroll.handle_min_length, handle, "{choice:?}");
        }
    }

    #[test]
    fn text_and_room_change_at_once_and_go_back() {
        let ctx = Context::default();
        wiz_ui::configure_product_local(&ctx, wiz_ui::Product::ShellWiz);
        let usual = measure(&ctx);
        let sized = |text, room| Now {
            text,
            room,
            touch: false,
        };
        apply(&ctx, sized(1.3, 1.25));
        let large = measure(&ctx);
        assert!(
            (large.0 / usual.0 - 1.3).abs() < 0.05,
            "{large:?} {usual:?}"
        );
        assert_eq!(large.1, 40.);
        apply(&ctx, sized(1., 1.));
        let back = measure(&ctx);
        assert!((back.0 - usual.0).abs() < 0.5);
        assert_eq!(back.1, usual.1);
    }
}
