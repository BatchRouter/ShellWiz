//! How a window gets from one place to the next, and how it comes and goes.
//! Only the picture moves. The window itself is at its new place at once, so
//! clicks never wait for a movement.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use smithay::utils::{Logical, Rectangle};

use crate::{layout::Area, spring};

/// Whether windows move at all. The shell can turn it off.
static ON: AtomicBool = AtomicBool::new(true);

pub fn turn(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

const LENGTH: Duration = Duration::from_millis(170);
/// Nobody waits for a window that is already closed.
const CLOSING: Duration = Duration::from_millis(120);
/// Across the whole screen.
const SLIDING: Duration = Duration::from_millis(240);
/// Until something else happens.
const HELD: Duration = Duration::MAX;
/// New windows start this much smaller.
const SMALLER: f64 = 0.94;

/// How a window looks for a moment: its place with the header, and how much
/// of it can be seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    pub area: Rectangle<f64, Logical>,
    pub solid: f32,
}

impl Shown {
    fn between(from: Self, to: Self, part: f64) -> Self {
        let mix = |a: f64, b: f64| a + (b - a) * part;
        let (a, b) = (from.area, to.area);
        let loc = (mix(a.loc.x, b.loc.x), mix(a.loc.y, b.loc.y));
        let size = (mix(a.size.w, b.size.w), mix(a.size.h, b.size.h));
        Self {
            area: Rectangle::new(loc.into(), size.into()),
            solid: mix(from.solid.into(), to.solid.into()) as f32,
        }
    }

    fn smaller(self) -> Self {
        let whole = self.area.size.to_point();
        let size = whole.upscale(SMALLER);
        let by = (whole - size).downscale(2.0);
        Self {
            area: Rectangle::new(self.area.loc + by, size.to_size()),
            solid: 0.0,
        }
    }

    pub fn beside(self, by: i32) -> Self {
        let mut area = self.area;
        area.loc.x += f64::from(by);
        Self { area, ..self }
    }

    /// Where something around the window is while the window looks like this:
    /// `whole` is to `real` as the answer is to this.
    pub fn with_edge(&self, real: Area, whole: Area) -> Rectangle<f64, Logical> {
        let (real, whole) = (real.to_f64(), whole.to_f64());
        let x = self.area.size.w / real.size.w.max(1.0);
        let y = self.area.size.h / real.size.h.max(1.0);
        let by = whole.loc - real.loc;
        let loc = (self.area.loc.x + by.x * x, self.area.loc.y + by.y * y);
        let size = (whole.size.w * x, whole.size.h * y);
        Rectangle::new(loc.into(), size.into())
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Motion {
    start: Instant,
    from: Shown,
    /// Where it goes. `None` is wherever the window is.
    to: Option<Shown>,
    length: Duration,
    /// How fast fingers threw it to the right, in points for a second.
    thrown: Option<f64>,
}

impl Motion {
    pub fn open(now: Instant, place: Area) -> Self {
        let whole = Shown {
            area: place.to_f64(),
            solid: 1.0,
        };
        Self::go(now, whole.smaller())
    }

    pub fn close(now: Instant, from: Shown) -> Self {
        Self {
            to: Some(from.smaller()),
            length: CLOSING,
            ..Self::go(now, from)
        }
    }

    /// From a workspace that is so far to the right, or left when below 0.
    /// `now_at` is where a window is that was still on its way out.
    pub fn from_side(now: Instant, real: Shown, now_at: Option<Shown>, by: i32) -> Self {
        Self {
            length: SLIDING,
            ..Self::go(now, now_at.unwrap_or(real.beside(by)))
        }
    }

    /// Where fingers have it, until they let go.
    pub fn held(now: Instant, at: Shown) -> Self {
        Self {
            to: Some(at),
            length: HELD,
            ..Self::go(now, at)
        }
    }

    pub fn held_still(&self) -> bool {
        self.length == HELD
    }

    /// To such a workspace, from where the window is at the moment.
    pub fn to_side(now: Instant, real: Shown, from: Shown, by: i32) -> Self {
        Self {
            to: Some(real.beside(by)),
            length: SLIDING,
            ..Self::go(now, from)
        }
    }

    /// From its old place to where it is now.
    pub fn go(now: Instant, from: Shown) -> Self {
        Self {
            start: now,
            from,
            to: None,
            length: LENGTH,
            thrown: None,
        }
    }

    /// Out of a button in the taskbar.
    pub fn out_of(now: Instant, button: Area) -> Self {
        Self::go(
            now,
            Shown {
                area: button.to_f64(),
                solid: 0.0,
            },
        )
    }

    /// Into that button.
    pub fn into(now: Instant, from: Shown, button: Area) -> Self {
        let to = Shown {
            area: button.to_f64(),
            solid: 0.0,
        };
        Self {
            to: Some(to),
            ..Self::go(now, from)
        }
    }

    /// Goes on with the speed of the fingers that let go.
    pub fn throw(&mut self, speed: f64) {
        self.thrown = Some(speed);
    }

    pub fn slides(&self) -> bool {
        self.length == SLIDING || self.held_still()
    }

    /// Whether the window is on its way out.
    pub fn leaves(&self) -> bool {
        self.to.is_some()
    }

    /// Its look now, or nothing when it has arrived. `real` is where the
    /// window is.
    pub fn at(&self, now: Instant, real: Shown) -> Option<Shown> {
        let passed = now.saturating_duration_since(self.start).as_secs_f64();
        if let Some(speed) = self.thrown {
            let mut shown = self.to.unwrap_or(real);
            let away = self.from.area.loc.x - shown.area.loc.x;
            // Neither further away nor past its place, where nothing is.
            let onward = speed * away < 0.0;
            let speed = if onward { speed } else { 0.0 };
            let speed = no_further(away, speed);
            let (away, speed) = spring::after(away, speed, passed);
            shown.area.loc.x += away;
            return (on() && !spring::rests(away, speed)).then_some(shown);
        }
        let part = passed / self.length.as_secs_f64();
        // Fast at first and soft at the end.
        let eased = 1.0 - (1.0 - part.min(1.0)).powi(3);
        let moves = part < 1.0 && on();
        moves.then(|| Shown::between(self.from, self.to.unwrap_or(real), eased))
    }
}

/// The speed that something may have on its way without going too far at all.
fn no_further(away: f64, speed: f64) -> f64 {
    if away > 0.0 {
        speed.max(-spring::PULL * away)
    } else {
        speed.min(-spring::PULL * away)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_back_speed_never_goes_past_the_place() {
        for (away, speed) in [(200.0, -30000.0), (-200.0, 30000.0), (-50.0, 100.0)] {
            let mut now = (away, no_further(away, speed));
            for _ in 0..60 {
                now = spring::after(now.0, now.1, 1.0 / 60.0);
                assert!(now.0 * away >= 0.0, "{away} {speed}: {now:?}");
            }
        }
        assert_eq!(no_further(200.0, 500.0), 500.0);
    }

    fn area(x: i32, y: i32, w: i32, h: i32) -> Area {
        Area::new((x, y).into(), (w, h).into())
    }

    fn real(place: Area) -> Shown {
        Shown {
            area: place.to_f64(),
            solid: 1.0,
        }
    }

    #[test]
    fn a_thrown_workspace_keeps_its_speed_and_stops_at_its_place() {
        let (start, place) = (Instant::now(), real(area(0, 0, 800, 600)));
        let at = |speed: f64, after: u64| {
            let mut motion = Motion::from_side(start, place, Some(place.beside(600)), 1000);
            assert!(motion.slides());
            motion.throw(speed);
            motion.at(start + Duration::from_millis(after), place)
        };
        assert_eq!(at(0.0, 0).unwrap().area.loc.x, 600.0);
        let (slow, fast) = (at(0.0, 60).unwrap(), at(-9000.0, 60).unwrap());
        assert!(fast.area.loc.x < slow.area.loc.x);
        for after in 0..400 {
            assert!(at(-50000.0, after).is_none_or(|shown| shown.area.loc.x >= 0.0));
        }
        assert!(at(0.0, 400).is_none() && at(-50000.0, 400).is_none());
    }

    #[test]
    fn a_new_window_grows_into_its_place() {
        let (start, place) = (Instant::now(), area(100, 100, 200, 100));
        let motion = Motion::open(start, place);
        let first = motion.at(start, real(place)).unwrap();
        assert_eq!(first.solid, 0.0);
        assert_eq!((first.area.loc.x, first.area.loc.y), (106.0, 103.0));
        assert_eq!((first.area.size.w, first.area.size.h), (188.0, 94.0));
        let later = motion.at(start + LENGTH / 2, real(place)).unwrap();
        assert!(later.solid > 0.8 && later.area.size.w > 197.0);
        assert_eq!(motion.at(start + LENGTH, real(place)), None);
        assert!(!motion.leaves());
    }

    #[test]
    fn a_minimized_window_goes_to_its_button() {
        let (start, place, button) = (Instant::now(), area(0, 0, 800, 600), area(40, 700, 48, 40));
        let motion = Motion::into(start, real(place), button);
        assert!(motion.leaves());
        let last = motion.at(start + LENGTH * 99 / 100, real(place)).unwrap();
        assert!(last.solid < 0.01 && (last.area.loc.x - 40.0).abs() < 0.5);
    }

    #[test]
    fn a_closed_window_gets_smaller_and_goes() {
        let (start, place) = (Instant::now(), real(area(100, 100, 200, 100)));
        let motion = Motion::close(start, place);
        assert_eq!(motion.at(start, place), Some(place));
        let last = motion.at(start + CLOSING * 99 / 100, place).unwrap();
        assert!(last.solid < 0.01 && last.area.size.w < 189.0 && last.area.loc.x > 105.0);
        assert_eq!(motion.at(start + CLOSING, place), None);
    }

    #[test]
    fn workspaces_lie_beside_each_other() {
        let (start, place) = (Instant::now(), real(area(100, 50, 200, 100)));
        let left = |motion: Motion, part| motion.at(start + SLIDING * part / 100, place).unwrap();
        let (come, go) = (
            Motion::from_side(start, place, None, 1000),
            Motion::to_side(start, place, place, -1000),
        );
        assert_eq!(left(come, 0).area.loc.x, 1100.0);
        assert!((left(come, 99).area.loc.x - 100.0).abs() < 0.1);
        assert_eq!(left(go, 0), place);
        assert!((left(go, 99).area.loc.x + 900.0).abs() < 0.1);
        // Both keep the same distance all the way, and stay solid.
        for part in [10, 50, 80] {
            let (one, two) = (left(come, part), left(go, part));
            assert!((one.area.loc.x - two.area.loc.x - 1000.0).abs() < 0.001);
            assert_eq!((one.solid, one.area.loc.y), (1.0, 50.0));
        }
        assert!(come.slides() && !come.leaves() && go.leaves());
    }

    #[test]
    fn a_quick_way_back_begins_where_the_window_is() {
        let (start, place) = (Instant::now(), real(area(100, 50, 200, 100)));
        let half = start + SLIDING / 4;
        let on_the_way = Motion::to_side(start, place, place, -1000).at(half, place);
        assert!(on_the_way.unwrap().area.loc.x < 0.0);
        let back = Motion::from_side(half, place, on_the_way, -1000);
        assert_eq!(back.at(half, place), on_the_way);
        // And away again goes to the same place as before.
        let turn = half + SLIDING / 4;
        let again = Motion::to_side(turn, place, back.at(turn, place).unwrap(), -1000);
        assert_eq!(again.at(turn, place), back.at(turn, place));
        let last = again.at(turn + SLIDING * 99 / 100, place).unwrap();
        assert!((last.area.loc.x + 900.0).abs() < 0.1);
    }

    #[test]
    fn fingers_hold_a_window_still() {
        let (start, place) = (Instant::now(), real(area(100, 50, 200, 100)));
        let motion = Motion::held(start, place.beside(-300));
        for passed in [Duration::ZERO, Duration::from_secs(3600)] {
            assert_eq!(motion.at(start + passed, place), Some(place.beside(-300)));
        }
        assert!(motion.slides() && motion.leaves() && motion.held_still());
    }

    #[test]
    fn a_shadow_goes_along_with_its_window() {
        let half = Shown {
            area: area(100, 100, 50, 50).to_f64(),
            solid: 1.0,
        };
        let whole = half.with_edge(area(0, 0, 100, 100), area(-20, -10, 140, 130));
        assert_eq!(whole, area(90, 95, 70, 65).to_f64());
    }

    #[test]
    fn a_window_follows_when_it_gets_a_new_place_on_the_way() {
        let start = Instant::now();
        let motion = Motion::go(start, real(area(0, 0, 100, 100)));
        let half = |place| {
            motion
                .at(start + LENGTH / 2, real(place))
                .unwrap()
                .area
                .loc
                .x
        };
        assert!(half(area(800, 0, 100, 100)) > half(area(400, 0, 100, 100)));
    }
}
