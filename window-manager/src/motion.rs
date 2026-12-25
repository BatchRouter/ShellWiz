//! How a window gets from one place to the next, and how it comes and goes.
//! Only the picture moves. The window itself is at its new place at once, so
//! clicks never wait for a movement.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use smithay::utils::{Logical, Rectangle};

use crate::layout::Area;

/// Whether windows move at all. The shell can turn it off.
static ON: AtomicBool = AtomicBool::new(true);

pub fn turn(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

const LENGTH: Duration = Duration::from_millis(170);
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
}

#[derive(Clone, Copy, Debug)]
pub struct Motion {
    start: Instant,
    from: Shown,
    /// Where it goes. `None` is wherever the window is.
    to: Option<Shown>,
}

impl Motion {
    pub fn open(now: Instant, place: Area) -> Self {
        let place = place.to_f64();
        let size = place.size.to_point().upscale(SMALLER).to_size();
        let by = (place.size.to_point() - size.to_point()).downscale(2.0);
        let area = Rectangle::new(place.loc + by, size);
        Self {
            start: now,
            from: Shown { area, solid: 0.0 },
            to: None,
        }
    }

    /// From its old place to where it is now.
    pub fn go(now: Instant, from: Shown) -> Self {
        Self {
            start: now,
            from,
            to: None,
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
            start: now,
            from,
            to: Some(to),
        }
    }

    /// Whether the window is on its way out.
    pub fn leaves(&self) -> bool {
        self.to.is_some()
    }

    /// Its look now, or nothing when it has arrived. `real` is where the
    /// window is.
    pub fn at(&self, now: Instant, real: Shown) -> Option<Shown> {
        let part = now.saturating_duration_since(self.start).as_secs_f64() / LENGTH.as_secs_f64();
        // Fast at first and soft at the end.
        let eased = 1.0 - (1.0 - part.min(1.0)).powi(3);
        let moves = part < 1.0 && ON.load(Ordering::Relaxed);
        moves.then(|| Shown::between(self.from, self.to.unwrap_or(real), eased))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
