//! Where a dragged window goes: into a part of the screen at its edges, and
//! right against its neighbours on the way.

use smithay::utils::{Logical, Point};

use crate::{
    layout::Area,
    layouts::{self, Command},
};

/// So close to an edge of the screen, the window takes a part of it.
const EDGE: f64 = 8.0;

/// What the shell can choose about moving windows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moving {
    /// The edges of the screen give a window a half or a quarter of it.
    pub snap: bool,
    /// So close to another edge, a window sticks to it. 0 is off.
    pub stick: i32,
}

impl Default for Moving {
    fn default() -> Self {
        Self {
            snap: true,
            stick: 10,
        }
    }
}

/// The part of the screen that a window gets when it is let go here.
pub fn part(at: Point<f64, Logical>, screen: Area) -> Option<Command> {
    let screen = screen.to_f64();
    let (x, y) = (at.x - screen.loc.x, at.y - screen.loc.y);
    let left = x < EDGE;
    if left || x >= screen.size.w - EDGE {
        let height = y / screen.size.h.max(1.0);
        return Some(match (left, height) {
            (true, ..0.25) => Command::TopLeft,
            (false, ..0.25) => Command::TopRight,
            (true, 0.75..) => Command::BottomLeft,
            (false, 0.75..) => Command::BottomRight,
            (true, _) => Command::Left,
            (false, _) => Command::Right,
        });
    }
    (y < EDGE).then_some(Command::Maximize)
}

/// The place of that part, for the window with its header.
pub fn place(part: Command, free: Area) -> Option<Area> {
    let end = free.loc + free.size;
    let [left, top, right, bottom] = layouts::zone(part, [free.loc.x, free.loc.y, end.x, end.y])?;
    Some(Area::new(
        (left, top).into(),
        (right - left, bottom - top).into(),
    ))
}

/// How far a window has to move to touch the closest edges around it. All
/// areas are with headers.
pub fn stick(moving: Area, free: Area, others: &[Area], within: i32) -> Point<i32, Logical> {
    let sides = |area: Area| {
        let end = area.loc + area.size;
        ((area.loc.x, end.x), (area.loc.y, end.y))
    };
    let (own_x, own_y) = sides(moving);
    let (free_x, free_y) = sides(free);
    let (mut by_x, mut by_y) = (Shortest(within), Shortest(within));
    by_x.try_all([free_x.0 - own_x.0, free_x.1 - own_x.1]);
    by_y.try_all([free_y.0 - own_y.0, free_y.1 - own_y.1]);
    let beside = |a: (i32, i32), b: (i32, i32)| a.0 <= b.1 + within && b.0 <= a.1 + within;
    for other in others {
        let (x, y) = sides(*other);
        // Only what is next to the window, not on the other end of the screen.
        if beside(own_y, y) {
            by_x.try_all([x.1 - own_x.0, x.0 - own_x.1, x.0 - own_x.0, x.1 - own_x.1]);
        }
        if beside(own_x, x) {
            by_y.try_all([y.1 - own_y.0, y.0 - own_y.1, y.0 - own_y.0, y.1 - own_y.1]);
        }
    }
    (by_x.found(within), by_y.found(within)).into()
}

/// Keeps the shortest way, which starts just out of reach.
struct Shortest(i32);

impl Shortest {
    fn try_all(&mut self, ways: impl IntoIterator<Item = i32>) {
        for way in ways {
            if way.abs() < self.0.abs() {
                self.0 = way;
            }
        }
    }

    fn found(self, within: i32) -> i32 {
        if self.0 == within { 0 } else { self.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, y: i32, w: i32, h: i32) -> Area {
        Area::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn the_edges_of_a_screen_give_a_part_of_it() {
        let screen = area(1920, 0, 1000, 800);
        let cases = [
            ((1921.0, 400.0), Some(Command::Left)),
            ((1921.0, 20.0), Some(Command::TopLeft)),
            ((1921.0, 790.0), Some(Command::BottomLeft)),
            ((2919.0, 400.0), Some(Command::Right)),
            ((2919.0, 0.0), Some(Command::TopRight)),
            ((2919.0, 799.0), Some(Command::BottomRight)),
            ((2400.0, 0.0), Some(Command::Maximize)),
            ((2400.0, 799.0), None),
            ((2400.0, 400.0), None),
        ];
        for (at, wanted) in cases {
            assert_eq!(part(at.into(), screen), wanted, "{at:?}");
        }
        assert_eq!(place(Command::Right, screen), Some(area(2420, 0, 500, 800)));
        assert_eq!(place(Command::Restore, screen), None);
    }

    #[test]
    fn a_window_sticks_to_what_is_close() {
        let free = area(0, 0, 1000, 700);
        let other = area(300, 100, 200, 200);
        let by = |moving, others: &[Area]| {
            let by = stick(moving, free, others, 10);
            (by.x, by.y)
        };
        // The corner of the screen.
        assert_eq!(by(area(6, -4, 100, 100), &[]), (-6, 4));
        assert_eq!(by(area(893, 595, 100, 100), &[]), (7, 5));
        assert_eq!(by(area(50, 50, 100, 100), &[]), (0, 0));
        // Right of the other window, with the upper edges in one line.
        assert_eq!(by(area(507, 94, 100, 100), &[other]), (-7, 6));
        // Left of it, and too far below for its upper edge.
        assert_eq!(by(area(195, 180, 100, 60), &[other]), (5, 0));
        // Far below, it does not matter.
        assert_eq!(by(area(507, 500, 100, 100), &[other]), (0, 0));
        // It never moves without a reason, nor when turned off.
        assert_eq!(by(area(0, 0, 100, 100), &[]), (0, 0));
        assert_eq!(stick(area(3, 3, 9, 9), free, &[other], 0), (0, 0).into());
    }
}
