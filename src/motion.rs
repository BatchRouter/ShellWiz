//! Whether things move: the person's own choice, and the system's.
#[cfg(target_os = "linux")]
#[path = "linux/motion.rs"]
mod native;
#[cfg(windows)]
mod native {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };

    pub fn allowed() -> bool {
        let mut on = 1_i32;
        // SAFETY: this setting is one BOOL, which `on` has room for.
        unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0);
        }
        on != 0
    }

    /// The window is cut to its region, so nothing shows through it.
    pub fn blends() -> bool {
        false
    }

    /// The region follows the panel itself here.
    pub fn also_show(_window: isize, _area: Option<eframe::egui::Rect>) {}
}

use crate::spring;
use eframe::egui::{Context, Id, Vec2, ViewportId, vec2};
pub use native::{allowed, also_show, blends};

/// Call once per frame. `still` is for pictures and checks.
pub fn follow(ctx: &Context, still: bool) {
    let moving = !still && wiz_ui::theme::animations(ctx) && allowed();
    #[cfg(target_os = "linux")]
    if !still {
        native::tell(moving);
    }
    wiz_ui::motion::set(ctx, moving);
}

pub fn on(ctx: &Context) -> bool {
    ctx.global_style().animation_time > 0.
}

/// Something that a hand can take along.
#[derive(Clone, Copy)]
struct Thing {
    at: Vec2,
    speed: Vec2,
    /// When it was there. `None` while a hand holds it or it rests.
    since: Option<f64>,
    seen: (ViewportId, u64),
}

fn seen(ctx: &Context) -> (ViewportId, u64) {
    (ctx.viewport_id(), ctx.cumulative_pass_nr())
}

/// No hand is faster than this on purpose, and it limits how far something
/// goes past its place.
const FASTEST: f32 = 2500.;

fn hand(ctx: &Context) -> Vec2 {
    let speed = ctx.input(|input| input.pointer.velocity());
    speed * (FASTEST / speed.length().max(FASTEST))
}

/// Call while a hand holds something at `at`. Once this is no longer called,
/// [`spring`] goes on from there with the speed of the hand.
pub fn hold(ctx: &Context, id: Id, at: Vec2) {
    let thing = Thing {
        at,
        speed: hand(ctx),
        since: None,
        seen: seen(ctx),
    };
    ctx.data_mut(|data| data.insert_temp(id, thing));
}

/// Where something is on its way to `to`. Something new is there at once.
pub fn spring(ctx: &Context, id: Id, to: Vec2) -> Vec2 {
    let (now, seen) = (ctx.input(|input| input.time), seen(ctx));
    let known = ctx.data(|data| data.get_temp::<Thing>(id));
    let mut thing = known
        // What was away for a while does not go on from where it was.
        .filter(|thing| on(ctx) && (thing.seen.0 != seen.0 || thing.seen.1 + 1 >= seen.1))
        .unwrap_or(Thing {
            at: to,
            speed: Vec2::ZERO,
            since: None,
            seen,
        });
    let passed = thing.since.map_or(0., |since| (now - since).max(0.));
    let step = |at: f32, speed: f32, to: f32| {
        let (away, speed) = spring::after((at - to).into(), speed.into(), passed);
        if spring::rests(away, speed) {
            (to, 0.)
        } else {
            (to + away as f32, speed as f32)
        }
    };
    let (x, across) = step(thing.at.x, thing.speed.x, to.x);
    let (y, down) = step(thing.at.y, thing.speed.y, to.y);
    let at = vec2(x, y);
    let moves = at != to || across != 0. || down != 0.;
    thing = Thing {
        at,
        speed: vec2(across, down),
        since: moves.then_some(now),
        seen,
    };
    ctx.data_mut(|data| data.insert_temp(id, thing));
    if moves {
        ctx.request_repaint();
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Event, RawInput, pos2};

    /// One picture at `time`, with the pointer at `x` if there is one.
    fn picture<T>(ctx: &Context, time: f64, x: Option<f32>, draw: impl Fn(&Context) -> T) -> T {
        let mut answer = None;
        let input = RawInput {
            time: Some(time),
            events: x
                .map(|x| Event::PointerMoved(pos2(x, 5.)))
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| answer = Some(draw(ui.ctx())));
        answer.unwrap()
    }

    fn thrown(ctx: &Context, id: Id) {
        for step in 0..8 {
            let x = step as f32 * 15.;
            picture(ctx, f64::from(step) * 0.016, Some(x), |ctx| {
                hold(ctx, id, vec2(x, 0.));
            });
        }
    }

    #[test]
    fn a_thrown_thing_goes_on_and_comes_to_rest_at_its_place() {
        let (ctx, id) = (Context::default(), Id::new("thing"));
        wiz_ui::motion::set(&ctx, true);
        thrown(&ctx, id);
        let at = |time: f64| picture(&ctx, time, None, |ctx| spring(ctx, id, vec2(100., 40.)));
        // It starts where it was let go and flies past the place first.
        assert_eq!(at(0.128), vec2(105., 0.));
        assert!(at(0.144).x > 110.);
        let mut last = Vec2::ZERO;
        for step in 0..60 {
            last = at(0.16 + f64::from(step) * 0.016);
        }
        assert_eq!(last, vec2(100., 40.));
        // A new place later on starts a new way, not the end of an old one.
        let later = picture(&ctx, 60., None, |ctx| spring(ctx, id, vec2(300., 40.)));
        assert_eq!(later, vec2(100., 40.));
    }

    #[test]
    fn without_animations_it_is_there_at_once() {
        let (ctx, id) = (Context::default(), Id::new("thing"));
        wiz_ui::motion::set(&ctx, false);
        thrown(&ctx, id);
        let at = picture(&ctx, 0.128, None, |ctx| spring(ctx, id, vec2(100., 40.)));
        assert_eq!(at, vec2(100., 40.));
    }
}
