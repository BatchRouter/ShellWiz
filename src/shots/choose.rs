//! Which part of the picture is meant. Only calculations.

/// Left, top, right and bottom in pixels of the picture.
pub type Area = [i32; 4];

/// What a click or a drag takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Area,
    Window,
    Screen,
}

/// The part of an area that is inside, or nothing.
pub fn within(area: Area, bounds: Area) -> Option<Area> {
    let part = [
        area[0].max(bounds[0]),
        area[1].max(bounds[1]),
        area[2].min(bounds[2]),
        area[3].min(bounds[3]),
    ];
    (part[0] < part[2] && part[1] < part[3]).then_some(part)
}

/// The area between the two ends of a drag, in any direction.
pub fn dragged(from: [i32; 2], to: [i32; 2]) -> Area {
    [
        from[0].min(to[0]),
        from[1].min(to[1]),
        from[0].max(to[0]),
        from[1].max(to[1]),
    ]
}

/// A third of the screen in its middle, to start with the keyboard.
pub fn start(screen: Area) -> Area {
    let (width, height) = (screen[2] - screen[0], screen[3] - screen[1]);
    let left = screen[0] + width / 3;
    let top = screen[1] + height / 3;
    [left, top, left + width / 3, top + height / 3]
}

/// Arrows move the area, or move its right and lower edge.
pub fn nudged(area: Area, by: [i32; 2], resize: bool, bounds: Area) -> Area {
    let mut new = area;
    for (low, way) in by.into_iter().enumerate() {
        let high = low + 2;
        if resize {
            new[high] = (area[high] + way).clamp(area[low] + 1, bounds[high]);
        } else {
            let most = bounds[high] - area[high];
            let step = way.clamp((bounds[low] - area[low]).min(most), most);
            new[low] = area[low] + step;
            new[high] = area[high] + step;
        }
    }
    new
}

pub fn contains(area: Area, [x, y]: [i32; 2]) -> bool {
    (area[0]..area[2]).contains(&x) && (area[1]..area[3]).contains(&y)
}

/// The first of them at this place. The list starts with the one on top.
pub fn at(areas: &[Area], place: [i32; 2]) -> Option<usize> {
    areas.iter().position(|area| contains(*area, place))
}

/// The next one in the list, and around.
pub fn step(now: Option<usize>, count: usize, back: bool) -> Option<usize> {
    if count == 0 {
        return None;
    }
    let Some(now) = now else { return Some(0) };
    Some((now + if back { count - 1 } else { 1 }) % count)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = [0, 0, 300, 150];

    #[test]
    fn a_drag_may_go_any_way() {
        assert_eq!(dragged([9, 2], [3, 8]), [3, 2, 9, 8]);
        assert_eq!(within([-5, 10, 20, 500], SCREEN), Some([0, 10, 20, 150]));
        assert_eq!(within([5, 5, 5, 9], SCREEN), None);
    }

    #[test]
    fn arrows_stop_at_the_edges() {
        let area = start(SCREEN);
        assert_eq!(area, [100, 50, 200, 100]);
        assert_eq!(nudged(area, [-500, 1], false, SCREEN), [0, 51, 100, 101]);
        assert_eq!(
            nudged(area, [500, 500], false, SCREEN),
            [200, 100, 300, 150]
        );
        assert_eq!(nudged(area, [500, -500], true, SCREEN), [100, 50, 300, 51]);
    }

    #[test]
    fn the_upper_window_is_meant() {
        let windows = [[10, 10, 50, 50], [0, 0, 100, 100]];
        assert_eq!(at(&windows, [20, 20]), Some(0));
        assert_eq!(at(&windows, [50, 20]), Some(1));
        assert_eq!(at(&windows, [200, 20]), None);
        assert_eq!(step(None, 2, false), Some(0));
        assert_eq!(step(Some(1), 2, false), Some(0));
        assert_eq!(step(Some(0), 2, true), Some(1));
        assert_eq!(step(None, 0, false), None);
    }
}
