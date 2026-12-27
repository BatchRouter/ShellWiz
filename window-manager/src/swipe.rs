//! What a finger at an edge of the screen means. Only decisions, so that each
//! of them can be tested without a screen.

use std::time::Duration;

use smithay::utils::{Logical, Point};

use crate::{layout::Area, messages::Side};

/// A swipe starts this close to an edge.
const EDGE: f64 = 16.0;
/// So far the finger goes before it is clear which way it goes.
const CLEAR: f64 = 12.0;
/// Drawn this far in, it has arrived.
const FULL: f64 = 120.0;
/// A full-screen app keeps the edges until a second swipe within this time.
pub const AGAIN: Duration = Duration::from_secs(3);

/// The place of an edge in `Ask::Edges`: left, right, bottom and top.
pub fn number(side: Side) -> usize {
    match side {
        Side::Left => 0,
        Side::Right => 1,
        Side::Bottom => 2,
        Side::Top => 3,
    }
}

/// The edge that a finger came down on.
pub fn edge_of(at: Point<f64, Logical>, screen: Area) -> Option<Side> {
    let left = at.x - f64::from(screen.loc.x);
    let top = at.y - f64::from(screen.loc.y);
    let right = f64::from(screen.size.w) - left;
    let bottom = f64::from(screen.size.h) - top;
    [
        (left, Side::Left),
        (right, Side::Right),
        (bottom, Side::Bottom),
        (top, Side::Top),
    ]
    .into_iter()
    .filter(|(far, _)| (0.0..=EDGE).contains(far))
    .min_by(|one, other| one.0.total_cmp(&other.0))
    .map(|(_, side)| side)
}

/// How far the finger went away from its edge, and how far along it.
fn way(side: Side, from: Point<f64, Logical>, now: Point<f64, Logical>) -> (f64, f64) {
    let (x, y) = (now.x - from.x, now.y - from.y);
    match side {
        Side::Left => (x, y.abs()),
        Side::Right => (-x, y.abs()),
        Side::Top => (y, x.abs()),
        Side::Bottom => (-y, x.abs()),
    }
}

/// Whose a finger at an edge is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// It has not gone far enough to say.
    Wait,
    /// It is drawn in, so it is for the desktop.
    Swipe,
    /// It does something else, so the app gets it.
    GiveBack,
}

pub fn decide(side: Side, from: Point<f64, Logical>, now: Point<f64, Logical>) -> Verdict {
    let (inward, along) = way(side, from, now);
    if inward > CLEAR && inward >= along {
        Verdict::Swipe
    } else if along > CLEAR || inward < -CLEAR {
        Verdict::GiveBack
    } else {
        Verdict::Wait
    }
}

/// How far in from its edge the finger is, 1 when it has arrived.
pub fn progress(side: Side, from: Point<f64, Logical>, now: Point<f64, Logical>) -> f64 {
    (way(side, from, now).0 / FULL).clamp(0.0, 1.0)
}

/// Let go past half the way it happens, before that it does not. A short flick
/// is enough as well.
pub fn lands(progress: f64, lasted: Duration) -> bool {
    progress >= 0.5 || (progress >= 0.2 && lasted < Duration::from_millis(200))
}

/// The mark that grows out of the edge with the finger.
pub fn handle_area(side: Side, at: Point<f64, Logical>, screen: Area, progress: f64) -> Area {
    let deep = 4 + (progress * 28.0) as i32;
    let long = 160;
    let (x, y) = (at.x as i32, at.y as i32);
    let (left, top) = (screen.loc.x, screen.loc.y);
    let along = |middle: i32, start: i32, size: i32| {
        (middle - long / 2).clamp(start, (start + size - long).max(start))
    };
    let (place, size) = match side {
        Side::Left => ((left, along(y, top, screen.size.h)), (deep, long)),
        Side::Right => {
            let x = left + screen.size.w - deep;
            ((x, along(y, top, screen.size.h)), (deep, long))
        }
        Side::Top => ((along(x, left, screen.size.w), top), (long, deep)),
        Side::Bottom => {
            let y = top + screen.size.h - deep;
            ((along(x, left, screen.size.w), y), (long, deep))
        }
    };
    Area::new(place.into(), size.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Area {
        Area::new((100, 0).into(), (1000, 600).into())
    }

    fn at(x: f64, y: f64) -> Point<f64, Logical> {
        (x, y).into()
    }

    #[test]
    fn only_a_finger_at_an_edge_starts_a_swipe() {
        let of = |x, y| edge_of(at(x, y), screen());
        assert_eq!(of(105.0, 300.0), Some(Side::Left));
        assert_eq!(of(1095.0, 300.0), Some(Side::Right));
        assert_eq!(of(600.0, 590.0), Some(Side::Bottom));
        assert_eq!(of(600.0, 3.0), Some(Side::Top));
        // In a corner the nearer edge has it.
        assert_eq!(of(110.0, 598.0), Some(Side::Bottom));
        assert_eq!(of(600.0, 300.0), None);
        assert_eq!(of(50.0, 300.0), None);
    }

    #[test]
    fn a_finger_that_goes_along_the_edge_is_the_apps() {
        let from = at(1095.0, 300.0);
        let of = |x, y| decide(Side::Right, from, at(x, y));
        assert_eq!(of(1090.0, 305.0), Verdict::Wait);
        assert_eq!(of(1070.0, 310.0), Verdict::Swipe);
        // A scroll bar at the edge.
        assert_eq!(of(1093.0, 340.0), Verdict::GiveBack);
        assert_eq!(of(1109.0, 300.0), Verdict::GiveBack);
    }

    #[test]
    fn a_swipe_is_let_go_halfway_or_flicked() {
        let from = at(100.0, 300.0);
        assert_eq!(progress(Side::Left, from, at(160.0, 310.0)), 0.5);
        assert_eq!(progress(Side::Left, from, at(90.0, 300.0)), 0.0);
        assert_eq!(progress(Side::Bottom, from, at(100.0, 0.0)), 1.0);
        let slow = Duration::from_secs(1);
        assert!(lands(0.5, slow));
        assert!(!lands(0.45, slow));
        assert!(lands(0.25, Duration::from_millis(120)));
        assert!(!lands(0.1, Duration::from_millis(120)));
    }

    #[test]
    fn the_mark_grows_with_the_finger_and_stays_on_the_screen() {
        let small = handle_area(Side::Left, at(100.0, 590.0), screen(), 0.0);
        let large = handle_area(Side::Left, at(100.0, 590.0), screen(), 1.0);
        assert!(large.size.w > small.size.w);
        assert!(screen().contains_rect(large));
        let right = handle_area(Side::Right, at(1100.0, 0.0), screen(), 0.5);
        assert!(screen().contains_rect(right));
    }

    #[test]
    fn every_edge_has_its_number() {
        let all = [Side::Left, Side::Right, Side::Bottom, Side::Top];
        assert_eq!(all.map(number), [0, 1, 2, 3]);
    }
}
