//! Where a window and its frame are. Only numbers, so all of it can be tested.
//!
//! The place of a window is the place of its contents. The header is above it.

use smithay::utils::{Logical, Point, Rectangle, Size};

use crate::messages::Side;

/// The height of our header.
pub const HEADER: i32 = wiz_ui::header::HEIGHT as i32;
/// The thin line around a window.
pub const LINE: i32 = 1;
/// How far outside of the window its edge can still be dragged.
const REACH: i32 = 6;
/// How long the dragged part of a corner is.
const CORNER: i32 = 16;
/// No window gets smaller than this, so its buttons stay within reach.
const SMALLEST: (i32, i32) = (180, 60);

pub type Area = Rectangle<i32, Logical>;

/// The contents together with the header and the line.
pub fn outer(contents: Area) -> Area {
    Area::new(
        (contents.loc.x - LINE, contents.loc.y - HEADER).into(),
        (contents.size.w + 2 * LINE, contents.size.h + HEADER + LINE).into(),
    )
}

/// The lines left of, right of and below the contents, without the round
/// corners. What a line is thicker than [`LINE`] is over the contents, so that
/// the choice moves no window.
pub fn lines(contents: Area, thick: i32, radius: i32) -> [Area; 3] {
    let Area { loc, size } = outer(contents);
    let (right, bottom) = (loc.x + size.w, loc.y + size.h);
    let line = |x, y, w: i32, h: i32| Area::new((x, y).into(), (w.max(0), h.max(0)).into());
    let high = bottom - radius - contents.loc.y;
    let end = radius.max(thick);
    [
        line(loc.x, contents.loc.y, thick, high),
        line(right - thick, contents.loc.y, thick, high),
        line(loc.x + end, bottom - thick, size.w - 2 * end, thick),
    ]
}

/// The squares of the round corners at the lower left and the lower right.
pub fn lower_corners(contents: Area, radius: i32) -> [Area; 2] {
    let Area { loc, size } = outer(contents);
    let y = loc.y + size.h - radius;
    [loc.x, loc.x + size.w - radius].map(|x| Area::new((x, y).into(), (radius, radius).into()))
}

/// Takes the room of a bar off the free part of a screen, at the edge of the
/// screen that the bar is on. Its window also holds its open panels, so the
/// shape of that says nothing about the edge.
pub fn without(screen: Area, free: Area, bar: Area, reserve: i32, edge: Side) -> Area {
    // Where it starts says which screen it is on. Its size is still the old one
    // for a moment after it was moved to another edge.
    if !screen.contains(bar.loc) {
        return free;
    }
    let (mut left, mut top) = (free.loc.x, free.loc.y);
    let (mut right, mut bottom) = (left + free.size.w, top + free.size.h);
    let end = screen.loc + screen.size;
    match edge {
        Side::Bottom => bottom = bottom.min(end.y - reserve),
        Side::Top => top = top.max(screen.loc.y + reserve),
        Side::Left => left = left.max(screen.loc.x + reserve),
        Side::Right => right = right.min(end.x - reserve),
    }
    if right <= left || bottom <= top {
        return free;
    }
    Area::new((left, top).into(), (right - left, bottom - top).into())
}

/// Where a minimized window goes when its button is not known: to the bar's
/// edge of the screen, level with where it was.
pub fn toward(screen: Area, window: Area, edge: Side) -> Area {
    let size = Size::from((screen.size.w / 12, screen.size.h / 12));
    let x = window.loc.x + (window.size.w - size.w) / 2;
    let y = window.loc.y + (window.size.h - size.h) / 2;
    let end = screen.loc + screen.size;
    let at = match edge {
        Side::Bottom => (x, end.y - size.h),
        Side::Top => (x, screen.loc.y),
        Side::Left => (screen.loc.x, y),
        Side::Right => (end.x - size.w, y),
    };
    Area::new(at.into(), size)
}

/// The area that holds `at`, or the one closest to it.
pub fn nearest(areas: &[Area], at: Point<f64, Logical>) -> Option<usize> {
    let away = |area: &Area| {
        let by = into(*area, at) - at;
        by.x * by.x + by.y * by.y
    };
    let areas = areas.iter().enumerate();
    areas
        .min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b)))
        .map(|(index, _)| index)
}

/// Moves `at` the shortest way into one of the areas.
pub fn within(areas: &[Area], at: Point<f64, Logical>) -> Point<f64, Logical> {
    nearest(areas, at).map_or(at, |index| into(areas[index], at))
}

fn into(area: Area, at: Point<f64, Logical>) -> Point<f64, Logical> {
    // The far edge already belongs to the next screen.
    let side = |at: f64, start: i32, size: i32| {
        let start = f64::from(start);
        at.clamp(start, start + (f64::from(size) - 0.01).max(0.0))
    };
    (
        side(at.x, area.loc.x, area.size.w),
        side(at.y, area.loc.y, area.size.h),
    )
        .into()
}

/// The room for the contents when the whole window fills `area`.
pub fn contents(area: Area) -> Area {
    Area::new(
        (area.loc.x + LINE, area.loc.y + HEADER).into(),
        (
            (area.size.w - 2 * LINE).max(1),
            (area.size.h - HEADER - LINE).max(1),
        )
            .into(),
    )
}

/// Where something of this size goes in a smaller room, and how much smaller
/// it gets. It never gets larger than it is.
pub fn fit(size: Size<i32, Logical>, room: Area) -> (Point<i32, Logical>, f64) {
    let part = |room: i32, size: i32| f64::from(room) / f64::from(size.max(1));
    let factor = part(room.size.w, size.w)
        .min(part(room.size.h, size.h))
        .min(1.0);
    let middle = |room: i32, size: i32| (f64::from(room) - f64::from(size) * factor) / 2.0;
    let by = (
        middle(room.size.w, size.w) as i32,
        middle(room.size.h, size.h) as i32,
    );
    (room.loc + Point::from(by), factor)
}

/// The sides of a window that follow the pointer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Edges {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

impl Edges {
    pub fn any(self) -> bool {
        self.left || self.right || self.top || self.bottom
    }
}

/// What is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Nothing,
    Edge(Edges),
    Header,
    Contents,
}

/// `fixed` windows, such as maximized ones, have no edges to drag.
pub fn hit(window: Area, at: Point<f64, Logical>, fixed: bool) -> Hit {
    let frame = outer(window);
    let (x, y) = (at.x.floor() as i32, at.y.floor() as i32);
    let (left, top) = (frame.loc.x, frame.loc.y);
    let (right, bottom) = (left + frame.size.w, top + frame.size.h);
    if x < left - REACH || x >= right + REACH || y < top - REACH || y >= bottom + REACH {
        return Hit::Nothing;
    }
    let inside = x >= left && x < right && y >= top && y < bottom;
    if fixed {
        return match inside {
            false => Hit::Nothing,
            true if y < window.loc.y => Hit::Header,
            true => Hit::Contents,
        };
    }
    // The line belongs to the edge. The upper edge reaches a little into the header.
    let on = (
        x <= left,
        x >= right - LINE,
        y < top + 4,
        y >= bottom - LINE,
    );
    if on.0 || on.1 || on.2 || on.3 {
        // Along an edge, the last part counts as the corner.
        let edges = Edges {
            left: x < left + CORNER,
            right: x >= right - CORNER,
            top: y < top + CORNER,
            bottom: y >= bottom - CORNER,
        };
        let sides = on.0 || on.1;
        return Hit::Edge(Edges {
            left: edges.left && (on.0 || !sides),
            right: edges.right && (on.1 || !sides),
            top: edges.top && (on.2 || sides),
            bottom: edges.bottom && (on.3 || sides),
        });
    }
    if y < window.loc.y {
        Hit::Header
    } else {
        Hit::Contents
    }
}

/// The limits an app sets for its size. Zero means none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    pub min: Size<i32, Logical>,
    pub max: Size<i32, Logical>,
}

fn limit(value: i32, smallest: i32, min: i32, max: i32) -> i32 {
    let least = min.max(smallest);
    let most = if max > 0 { max.max(least) } else { i32::MAX };
    value.clamp(least, most)
}

/// The window after the pointer moved by `by` with these edges in hand. The
/// opposite edges stay where they are, also at the limits.
pub fn resize(start: Area, edges: Edges, by: Point<i32, Logical>, limits: Limits) -> Area {
    let grow = |low: bool, high: bool, by: i32| match (low, high) {
        (true, _) => -by,
        (_, true) => by,
        _ => 0,
    };
    let w = start.size.w + grow(edges.left, edges.right, by.x);
    let h = start.size.h + grow(edges.top, edges.bottom, by.y);
    let size: Size<i32, Logical> = (
        limit(w, SMALLEST.0, limits.min.w, limits.max.w),
        limit(h, SMALLEST.1, limits.min.h, limits.max.h),
    )
        .into();
    place(start, edges, size)
}

/// Where the window is when an app answers with `size`, which may be another
/// size than it was asked for.
pub fn place(start: Area, edges: Edges, size: Size<i32, Logical>) -> Area {
    let mut loc = start.loc;
    if edges.left {
        loc.x += start.size.w - size.w;
    }
    if edges.top {
        loc.y += start.size.h - size.h;
    }
    Area::new(loc, size)
}

/// Where a new window opens: in the middle, a step further for each one that
/// is there already, and never outside of `free`.
pub fn open_at(free: Area, size: Size<i32, Logical>, others: usize) -> Point<i32, Logical> {
    let whole = outer(Area::new((0, 0).into(), size)).size;
    let step = 32 * (others % 6) as i32;
    let along = |start: i32, room: i32, need: i32| {
        let middle = (room - need) / 2 - 64 + step;
        start + middle.clamp(0, (room - need).max(0))
    };
    (
        along(free.loc.x, free.size.w, whole.w) + LINE,
        along(free.loc.y, free.size.h, whole.h) + HEADER,
    )
        .into()
}

/// The same window on this part of the screen, smaller if it has to be.
pub fn inside(window: Area, free: Area) -> Area {
    let size: Size<i32, Logical> = (
        window.size.w.min(free.size.w),
        window.size.h.min(free.size.h),
    )
        .into();
    let last = free.loc + (free.size - size).to_point();
    let at = (
        window.loc.x.clamp(free.loc.x, last.x),
        window.loc.y.clamp(free.loc.y, last.y),
    );
    Area::new(at.into(), size)
}

/// Where a new window opens with its middle at the pointer.
pub fn open_around(
    free: Area,
    size: Size<i32, Logical>,
    at: Point<f64, Logical>,
) -> Point<i32, Logical> {
    let whole = outer(Area::new((0, 0).into(), size)).size;
    let along = |start: i32, room: i32, need: i32, at: f64| {
        let last = start + (room - need).max(0);
        (at.round() as i32 - need / 2).clamp(start, last)
    };
    (
        along(free.loc.x, free.size.w, whole.w, at.x) + LINE,
        along(free.loc.y, free.size.h, whole.h, at.y) + HEADER,
    )
        .into()
}

/// Where a new window covers the least of the others, as close to the middle
/// as that goes. The others are with their headers.
pub fn open_with_room(
    free: Area,
    size: Size<i32, Logical>,
    others: &[Area],
) -> Point<i32, Logical> {
    let whole = outer(Area::new((0, 0).into(), size)).size;
    // Beside another window, at an edge or in the middle: one of these is best.
    let spots = |start: i32, room: i32, need: i32, sides: &dyn Fn(&Area) -> (i32, i32)| {
        let last = start + (room - need).max(0);
        let mut all = vec![(start + last) / 2, start, last];
        for (from, to) in others.iter().map(sides) {
            all.extend(
                [from - need, to]
                    .into_iter()
                    .filter(|at| (start..=last).contains(at)),
            );
        }
        all
    };
    let across = spots(free.loc.x, free.size.w, whole.w, &|area| {
        (area.loc.x, area.loc.x + area.size.w)
    });
    let down = spots(free.loc.y, free.size.h, whole.h, &|area| {
        (area.loc.y, area.loc.y + area.size.h)
    });
    let covered = |spot: Area| -> i64 {
        let both = others.iter().filter_map(|other| other.intersection(spot));
        both.map(|both| i64::from(both.size.w) * i64::from(both.size.h))
            .sum()
    };
    let (middle_x, middle_y) = (across[0], down[0]);
    let places = across
        .iter()
        .flat_map(|x| down.iter().map(move |y| (*x, *y)));
    let best = places.min_by_key(|&(x, y)| {
        let away = i64::from((x - middle_x).abs()) + i64::from((y - middle_y).abs());
        (covered(Area::new((x, y).into(), whole)), away)
    });
    let (x, y) = best.unwrap_or((middle_x, middle_y));
    (x + LINE, y + HEADER).into()
}

/// The same place, as wide or as high as there is room.
pub fn along(own: Area, free: Area, wide: bool) -> Area {
    if wide {
        Area::new(
            (free.loc.x, own.loc.y).into(),
            (free.size.w, own.size.h).into(),
        )
    } else {
        Area::new(
            (own.loc.x, free.loc.y).into(),
            (own.size.w, free.size.h).into(),
        )
    }
}

/// The corner of a window that is closest to the pointer.
pub fn closest_corner(area: Area, at: Point<f64, Logical>) -> Edges {
    let middle = area.to_f64();
    let left = at.x < middle.loc.x + middle.size.w / 2.0;
    let top = at.y < middle.loc.y + middle.size.h / 2.0;
    Edges {
        left,
        right: !left,
        top,
        bottom: !top,
    }
}

/// Keeps enough of the header on the screen to take hold of it again.
pub fn keep_in_reach(window: Area, free: Area) -> Point<i32, Logical> {
    let grip = 80.min(window.size.w);
    let x = window.loc.x.clamp(
        free.loc.x + grip - window.size.w,
        free.loc.x + free.size.w - grip,
    );
    let top = free.loc.y + HEADER;
    let y = window
        .loc
        .y
        .clamp(top, (free.loc.y + free.size.h).max(top + 1) - 1);
    (x, y).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, y: i32, w: i32, h: i32) -> Area {
        Area::new((x, y).into(), (w, h).into())
    }

    #[test]
    fn the_line_goes_around_the_window_and_leaves_the_corners_open() {
        let contents = area(101, 152, 398, 247);
        let whole = outer(contents);
        for (thick, radius) in [(1, 0), (2, 0), (1, 4), (2, 8)] {
            let [left, right, below] = lines(contents, thick, radius);
            let end = whole.loc + whole.size;
            assert_eq!((left.loc.x, left.loc.y), (100, 152));
            assert_eq!(right.loc.x + right.size.w, end.x);
            assert_eq!(left.loc.y + left.size.h, end.y - radius);
            assert_eq!(below.loc.y + below.size.h, end.y);
            assert_eq!([left.size.w, below.size.h], [thick; 2]);
            assert!(!left.overlaps(below) && !right.overlaps(below));
            for corner in lower_corners(contents, radius) {
                assert!(whole.contains_rect(corner));
                assert!(
                    [left, right, below]
                        .iter()
                        .all(|line| !line.overlaps(corner))
                );
            }
        }
    }

    fn edges(names: &str) -> Edges {
        Edges {
            left: names.contains('l'),
            right: names.contains('r'),
            top: names.contains('t'),
            bottom: names.contains('b'),
        }
    }

    #[test]
    fn a_frame_and_its_contents_belong_together() {
        let window = area(100, 200, 640, 480);
        assert_eq!(outer(window), area(99, 148, 642, 533));
        assert_eq!(contents(outer(window)), window);
        assert_eq!(contents(area(0, 0, 1, 1)).size, (1, 1).into());
    }

    #[test]
    fn the_pointer_finds_header_edges_and_contents() {
        let window = area(100, 200, 640, 480);
        let at = |x: f64, y: f64| hit(window, (x, y).into(), false);
        assert_eq!(at(300., 170.), Hit::Header);
        assert_eq!(at(300., 300.), Hit::Contents);
        assert_eq!(at(20., 300.), Hit::Nothing);
        assert_eq!(at(95., 400.), Hit::Edge(edges("l")));
        assert_eq!(at(743., 400.), Hit::Edge(edges("r")));
        assert_eq!(at(400., 145.), Hit::Edge(edges("t")));
        assert_eq!(at(400., 684.), Hit::Edge(edges("b")));
        assert_eq!(at(97., 146.), Hit::Edge(edges("lt")));
        assert_eq!(at(742., 683.), Hit::Edge(edges("rb")));
        // Near the corner, but still on one side.
        assert_eq!(at(95., 674.), Hit::Edge(edges("lb")));
        assert_eq!(at(735., 684.), Hit::Edge(edges("rb")));
    }

    #[test]
    fn a_maximized_window_has_no_edges() {
        let window = contents(area(0, 0, 800, 600));
        assert_eq!(hit(window, (0., 0.).into(), true), Hit::Header);
        assert_eq!(hit(window, (0., 300.).into(), true), Hit::Contents);
        assert_eq!(hit(window, (-2., 300.).into(), true), Hit::Nothing);
    }

    #[test]
    fn the_other_side_stays_while_resizing() {
        let start = area(100, 200, 640, 480);
        let none = Limits::default();
        assert_eq!(
            resize(start, edges("rb"), (10, -20).into(), none),
            area(100, 200, 650, 460)
        );
        assert_eq!(
            resize(start, edges("lt"), (10, -20).into(), none),
            area(110, 180, 630, 500)
        );
        let limits = Limits {
            min: (600, 0).into(),
            max: (0, 500).into(),
        };
        let small = resize(start, edges("lt"), (500, -500).into(), limits);
        assert_eq!(small, area(140, 180, 600, 500));
        assert_eq!(small.loc.x + small.size.w, start.loc.x + start.size.w);
        assert_eq!(small.loc.y + small.size.h, start.loc.y + start.size.h);
        // Limits that contradict each other do not stop the program.
        let odd = Limits {
            min: (700, 700).into(),
            max: (10, 10).into(),
        };
        assert_eq!(
            resize(start, edges("r"), (0, 0).into(), odd).size,
            (700, 700).into()
        );
    }

    #[test]
    fn a_new_window_finds_the_free_place() {
        let free = Area::new((0, 0).into(), (1000, 800).into());
        let size = (398, 200).into();
        let at = |others: &[Area]| open_with_room(free, size, others);
        // Alone, it is in the middle.
        assert_eq!(at(&[]).x, 300 + LINE);
        // Beside a window on the left half, and as close to it as possible.
        let half = Area::new((0, 0).into(), (500, 800).into());
        assert_eq!(at(&[half]).x, 500 + LINE);
        // Without any room, not right on top of the one that is there.
        let large = Area::new((0, 0).into(), (1000, 800).into());
        let first = at(&[large]);
        let second = outer(Area::new(first, size));
        assert_ne!(at(&[large, second]), first);
        // Larger than the screen, its header can still be reached.
        let at = open_with_room(free, (2000, 2000).into(), &[]);
        assert_eq!((at.x, at.y), (LINE, HEADER));
    }

    #[test]
    fn a_new_window_opens_around_the_pointer_and_stays_inside() {
        let free = Area::new((0, 0).into(), (1000, 800).into());
        let at = |x: f64, y: f64| open_around(free, (398, 200).into(), (x, y).into());
        assert_eq!(at(500.0, 400.0).x, 300 + LINE);
        assert_eq!(at(2.0, 2.0), (LINE, HEADER).into());
        assert_eq!(at(999.0, 400.0).x, 600 + LINE);
    }

    #[test]
    fn the_corner_that_is_dragged_is_the_closest_one() {
        let area = Area::new((100, 100).into(), (400, 200).into());
        let corner = closest_corner(area, (450.0, 120.0).into());
        assert!(corner.right && corner.top && !corner.left && !corner.bottom);
    }

    #[test]
    fn new_windows_open_inside_and_not_on_top_of_each_other() {
        let free = area(0, 0, 1280, 720);
        let first = open_at(free, (640, 400).into(), 0);
        assert_ne!(first, open_at(free, (640, 400).into(), 1));
        for others in 0..12 {
            for size in [(640, 400), (1278, 667), (3000, 2000), (1, 1)] {
                let frame = outer(Area::new(open_at(free, size.into(), others), size.into()));
                assert!(frame.loc.x >= 0 && frame.loc.y >= 0, "{size:?} {frame:?}");
                if size.0 <= 1278 && size.1 <= 667 {
                    assert!(free.contains_rect(frame), "{size:?} {frame:?}");
                }
            }
        }
    }

    #[test]
    fn pictures_fit_into_their_room() {
        let room = area(100, 50, 200, 100);
        assert_eq!(fit((800, 400).into(), room), ((100, 50).into(), 0.25));
        assert_eq!(fit((400, 400).into(), room), ((150, 50).into(), 0.25));
        // A small window stays as sharp as it is.
        assert_eq!(fit((100, 40).into(), room), ((150, 80).into(), 1.0));
    }

    #[test]
    fn bars_take_room_at_their_edge() {
        let screen = area(1920, 0, 1280, 720);
        let all = |bars: &[(Area, i32, Side)]| {
            bars.iter().fold(screen, |free, (bar, reserve, edge)| {
                without(screen, free, *bar, *reserve, *edge)
            })
        };
        let below = (area(1920, 80, 1280, 640), 48, Side::Bottom);
        assert_eq!(all(&[below]), area(1920, 0, 1280, 672));
        // A bar that floats a little keeps its gap free as well.
        let floating = (area(1920, 80, 1280, 640), 56, Side::Bottom);
        assert_eq!(all(&[floating]), area(1920, 0, 1280, 664));
        let above = (area(1920, 0, 1280, 640), 30, Side::Top);
        assert_eq!(all(&[above, below]), area(1920, 30, 1280, 642));
        // The window of a column with room for its panels can be wider than
        // the screen is high.
        let left = (area(1920, 0, 900, 720), 56, Side::Left);
        assert_eq!(all(&[left]), area(1976, 0, 1224, 720));
        let right = (area(2300, 0, 900, 720), 56, Side::Right);
        assert_eq!(all(&[right]), area(1920, 0, 1224, 720));
        // Just moved from the right edge to the bottom, with its old size.
        let moved = (area(1920, 80, 900, 720), 48, Side::Bottom);
        assert_eq!(all(&[moved]), area(1920, 0, 1280, 672));
        // A bar on another screen, and one that leaves nothing.
        let other = (area(0, 80, 1280, 640), 48, Side::Bottom);
        assert_eq!(all(&[other]), screen);
        assert_eq!(
            all(&[(area(1920, 80, 1280, 640), 800, Side::Bottom)]),
            screen
        );
    }

    #[test]
    fn a_minimized_window_goes_to_the_edge_of_the_bar() {
        let screen = area(1920, 0, 1200, 720);
        let window = area(2000, 100, 400, 300);
        let to = |edge| toward(screen, window, edge);
        assert_eq!(to(Side::Bottom), area(2150, 660, 100, 60));
        assert_eq!(to(Side::Top), area(2150, 0, 100, 60));
        assert_eq!(to(Side::Left), area(1920, 220, 100, 60));
        assert_eq!(to(Side::Right), area(3020, 220, 100, 60));
    }

    #[test]
    fn the_pointer_stays_on_the_screens() {
        let screens = [area(0, 0, 1920, 1080), area(1920, 200, 1280, 720)];
        let on = |x: f64, y: f64| {
            let at = within(&screens, (x, y).into());
            (
                nearest(&screens, at).unwrap(),
                at.x.round() as i32,
                at.y.round() as i32,
            )
        };
        assert_eq!(on(100., 100.), (0, 100, 100));
        assert_eq!(on(-50., 2000.), (0, 0, 1080));
        assert_eq!(on(1920., 300.), (1, 1920, 300));
        // Next to the smaller screen, but above it.
        assert_eq!(on(2500., 0.), (1, 2500, 200));
        assert_eq!(on(1950., 10.), (0, 1920, 10));
        assert_eq!(within(&[], (7., 8.).into()), (7., 8.).into());
        assert_eq!(nearest(&[], (7., 8.).into()), None);
    }

    #[test]
    fn a_header_never_leaves_the_screen() {
        let free = area(0, 0, 1280, 720);
        for at in [(-5000, -5000), (5000, 5000), (300, 300), (-400, 40)] {
            let window = Area::new(at.into(), (640, 400).into());
            let loc = keep_in_reach(window, free);
            let header = area(loc.x, loc.y - HEADER, 640, HEADER);
            let seen = header.intersection(free).unwrap();
            assert!(seen.size.w >= 80 && loc.y >= HEADER, "{at:?} {loc:?}");
        }
        let small = Area::new((300, 300).into(), (640, 400).into());
        assert_eq!(keep_in_reach(small, free), (300, 300).into());
    }
}
