//! Which corner of the screen the pointer is in, and when that means something.
use crate::layouts::Bounds;
use std::time::{Duration, Instant};

/// So close to both edges is in the corner.
const REACH: f64 = 2.0;

/// The corner at this place: 0 and 1 are left and right at the top, 2 and 3 at
/// the bottom. Where the pointer can go on to another display, there is none.
pub fn corner(displays: &[Bounds], x: f64, y: f64) -> Option<usize> {
    let on = |x: f64, y: f64| {
        displays.iter().find(|&&[left, top, right, bottom]| {
            (f64::from(left)..f64::from(right)).contains(&x)
                && (f64::from(top)..f64::from(bottom)).contains(&y)
        })
    };
    let [left, top, right, bottom] = on(x, y)?.map(f64::from);
    let (is_left, is_right) = (x < left + REACH, x >= right - REACH);
    let (is_top, is_bottom) = (y < top + REACH, y >= bottom - REACH);
    if !(is_left || is_right) || !(is_top || is_bottom) {
        return None;
    }
    let beside = if is_left { left - 1.0 } else { right + 1.0 };
    let beyond = if is_top { top - 1.0 } else { bottom + 1.0 };
    if on(beside, y).is_some() || on(x, beyond).is_some() {
        return None;
    }
    Some(usize::from(!is_left) + 2 * usize::from(!is_top))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Nothing,
    /// Look again after this long, also when the pointer does not move.
    Wait(Duration),
    Start(usize),
}

/// Follows one stay in a corner. It starts something once, and then the
/// pointer has to leave first.
#[derive(Debug, Default)]
pub struct Watch {
    here: Option<(usize, Instant)>,
    done: bool,
}

impl Watch {
    /// `held` says that a mouse button is down. Somebody who drags a window
    /// into the corner or clicks there means that and nothing else.
    pub fn look(
        &mut self,
        corner: Option<usize>,
        held: bool,
        rest: Duration,
        now: Instant,
    ) -> Next {
        let Some(corner) = corner else {
            *self = Self::default();
            return Next::Nothing;
        };
        let since = match self.here {
            Some((last, since)) if last == corner => since,
            _ => {
                self.done = false;
                now
            }
        };
        self.here = Some((corner, since));
        self.done |= held;
        if self.done {
            return Next::Nothing;
        }
        let left = (since + rest).saturating_duration_since(now);
        if !left.is_zero() {
            return Next::Wait(left);
        }
        self.done = true;
        Next::Start(corner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: Duration = Duration::from_millis(250);

    #[test]
    fn each_corner_of_one_display() {
        let one = [[0, 0, 1920, 1080]];
        assert_eq!(corner(&one, 0.0, 0.0), Some(0));
        assert_eq!(corner(&one, 1919.0, 1.0), Some(1));
        assert_eq!(corner(&one, 1.9, 1079.0), Some(2));
        assert_eq!(corner(&one, 1919.99, 1079.99), Some(3));
        for (x, y) in [(0.0, 500.0), (900.0, 0.0), (2.0, 0.0), (0.0, 2.0)] {
            assert_eq!(corner(&one, x, y), None, "{x} {y}");
        }
        assert_eq!(corner(&one, -5.0, -5.0), None);
        assert_eq!(corner(&[], 0.0, 0.0), None);
    }

    #[test]
    fn no_corner_where_the_pointer_goes_on() {
        // The right one is lower, so its upper left corner is at an edge.
        let two = [[0, 0, 1920, 1080], [1920, 200, 3200, 1224]];
        assert_eq!(corner(&two, 0.0, 0.0), Some(0));
        assert_eq!(corner(&two, 1919.0, 0.0), Some(1));
        assert_eq!(corner(&two, 1919.0, 1079.0), None);
        assert_eq!(corner(&two, 1920.0, 200.0), None);
        assert_eq!(corner(&two, 1920.0, 1223.0), Some(2));
        assert_eq!(corner(&two, 3199.0, 200.0), Some(1));
        // One above the other.
        let stack = [[0, 0, 100, 100], [0, 100, 100, 200]];
        assert_eq!(corner(&stack, 0.0, 99.0), None);
        assert_eq!(corner(&stack, 0.0, 199.0), Some(2));
    }

    #[test]
    fn a_rest_starts_it_once() {
        let (mut watch, start) = (Watch::default(), Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(watch.look(Some(0), false, REST, at(0)), Next::Wait(REST));
        let left = Next::Wait(Duration::from_millis(50));
        assert_eq!(watch.look(Some(0), false, REST, at(200)), left);
        assert_eq!(watch.look(Some(0), false, REST, at(250)), Next::Start(0));
        assert_eq!(watch.look(Some(0), false, REST, at(900)), Next::Nothing);
        // Only after it has left the corner.
        assert_eq!(watch.look(None, false, REST, at(950)), Next::Nothing);
        assert_eq!(watch.look(Some(0), false, REST, at(1000)), Next::Wait(REST));
        // Another corner starts anew.
        assert_eq!(watch.look(Some(3), false, REST, at(1200)), Next::Wait(REST));
        assert_eq!(watch.look(Some(3), false, REST, at(1450)), Next::Start(3));
    }

    #[test]
    fn a_held_button_means_something_else() {
        let (mut watch, now) = (Watch::default(), Instant::now());
        assert_eq!(watch.look(Some(1), true, REST, now), Next::Nothing);
        // Also after letting go, until the pointer has left.
        assert_eq!(
            watch.look(Some(1), false, REST, now + 4 * REST),
            Next::Nothing
        );
        watch.look(None, false, REST, now + 5 * REST);
        let again = now + 6 * REST;
        assert_eq!(watch.look(Some(1), false, REST, again), Next::Wait(REST));
    }

    #[test]
    fn without_a_rest_it_starts_at_once() {
        let mut watch = Watch::default();
        let now = Instant::now();
        assert_eq!(
            watch.look(Some(2), false, Duration::ZERO, now),
            Next::Start(2)
        );
    }
}
