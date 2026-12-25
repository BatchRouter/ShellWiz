//! Moving a tray icon by hand: where it would land and when it was let go.
use eframe::egui::{Pos2, Rect, Vec2};

/// How far the pointer goes before a press is no longer a click, as on the
/// apps of the taskbar.
const START: f32 = 6.0;

/// The icons on the bar, right-aligned in slots of one width.
#[derive(Clone, Copy)]
pub(crate) struct Row {
    pub(crate) zone: Rect,
    pub(crate) right: f32,
    pub(crate) pitch: f32,
    /// How many are there besides the one in the hand.
    pub(crate) others: usize,
    /// The arrow. What is dropped on it goes behind it.
    pub(crate) arrow: Rect,
    /// In a column "right" is the lower end, and places go downward.
    pub(crate) vertical: bool,
}

/// The icons behind the arrow, in the open panel.
#[derive(Clone, Copy)]
pub(crate) struct Grid {
    pub(crate) zone: Rect,
    pub(crate) first: Pos2,
    pub(crate) pitch: Vec2,
    pub(crate) columns: usize,
    pub(crate) others: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Goal {
    Bar(usize),
    /// Behind the arrow. `usize::MAX` is its end.
    Hidden(usize),
}

pub(crate) fn goal(point: Pos2, row: Option<Row>, grid: Option<Grid>) -> Option<Goal> {
    if let Some(row) = row {
        if row.arrow.contains(point) {
            return Some(Goal::Hidden(usize::MAX));
        }
        if row.zone.contains(point) {
            let left = row.right - (row.others + 1) as f32 * row.pitch;
            let along = if row.vertical { point.y } else { point.x };
            let at = ((along - left) / row.pitch).floor().max(0.0) as usize;
            return Some(Goal::Bar(at.min(row.others)));
        }
    }
    let grid = grid.filter(|grid| grid.zone.contains(point))?;
    let step = (point - grid.first) / grid.pitch;
    let column = (step.x.floor().max(0.0) as usize).min(grid.columns.saturating_sub(1));
    let line = step.y.floor().max(0.0) as usize;
    let at = line.saturating_mul(grid.columns).saturating_add(column);
    Some(Goal::Hidden(at.min(grid.others)))
}

pub(crate) struct Held {
    pub(crate) id: String,
    origin: Pos2,
    /// From the middle of the icon to the pointer.
    pub(crate) grip: Vec2,
    pub(crate) pointer: Pos2,
    pub(crate) moving: bool,
    given_up: bool,
}

#[derive(Default)]
pub(crate) struct Drag {
    held: Option<Held>,
}

impl Drag {
    pub(crate) fn press(&mut self, id: &str, origin: Pos2, middle: Pos2) {
        if self.held.is_none() {
            self.held = Some(Held {
                id: id.to_owned(),
                origin,
                grip: origin - middle,
                pointer: origin,
                moving: false,
                given_up: false,
            });
        }
    }

    /// The icon that is in the hand now.
    pub(crate) fn lifted(&self) -> Option<&Held> {
        self.held
            .as_ref()
            .filter(|held| held.moving && !held.given_up)
    }

    /// Also true for one that was given up and is still held.
    pub(crate) fn moving(&self) -> bool {
        self.held.as_ref().is_some_and(|held| held.moving)
    }

    /// Returns the icon and the point where it was let go.
    pub(crate) fn update(
        &mut self,
        pointer: Option<Pos2>,
        down: bool,
        escape: bool,
    ) -> Option<(String, Pos2)> {
        let held = self.held.as_mut()?;
        held.pointer = pointer.unwrap_or(held.pointer);
        held.moving |= (held.pointer - held.origin).length() > START;
        held.given_up |= held.moving && escape;
        if down {
            return None;
        }
        self.held
            .take()
            .filter(|held| held.moving && !held.given_up)
            .map(|held| (held.id, held.pointer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{pos2, vec2};

    fn row() -> Row {
        Row {
            zone: Rect::from_min_max(pos2(100.0, 500.0), pos2(200.0, 548.0)),
            right: 200.0,
            pitch: 32.0,
            others: 2,
            arrow: Rect::from_min_max(pos2(204.0, 500.0), pos2(240.0, 548.0)),
            vertical: false,
        }
    }

    fn grid() -> Grid {
        Grid {
            zone: Rect::from_min_max(pos2(0.0, 100.0), pos2(300.0, 400.0)),
            first: pos2(10.0, 110.0),
            pitch: vec2(140.0, 43.0),
            columns: 2,
            others: 4,
        }
    }

    #[test]
    fn it_lands_on_the_bar_on_the_arrow_or_in_the_panel() {
        let at = |x, y| goal(pos2(x, y), Some(row()), Some(grid()));
        assert_eq!(at(105.0, 520.0), Some(Goal::Bar(0)));
        assert_eq!(at(140.0, 520.0), Some(Goal::Bar(1)));
        assert_eq!(at(199.0, 520.0), Some(Goal::Bar(2)));
        assert_eq!(at(220.0, 520.0), Some(Goal::Hidden(usize::MAX)));
        assert_eq!(at(20.0, 120.0), Some(Goal::Hidden(0)));
        assert_eq!(at(200.0, 160.0), Some(Goal::Hidden(3)));
        assert_eq!(at(200.0, 390.0), Some(Goal::Hidden(4)));
        assert_eq!(at(700.0, 50.0), None);
        assert_eq!(goal(pos2(20.0, 120.0), Some(row()), None), None);
    }

    #[test]
    fn a_column_counts_its_places_downward() {
        let row = Row {
            zone: Rect::from_min_max(pos2(0.0, 100.0), pos2(56.0, 200.0)),
            vertical: true,
            ..row()
        };
        let at = |y| goal(pos2(20.0, y), Some(row), None);
        assert_eq!(at(105.0), Some(Goal::Bar(0)));
        assert_eq!(at(199.0), Some(Goal::Bar(2)));
    }

    #[test]
    fn a_click_is_no_drag_and_escape_gives_it_up() {
        let mut drag = Drag::default();
        drag.press("a", pos2(10.0, 10.0), pos2(8.0, 10.0));
        assert_eq!(drag.update(Some(pos2(13.0, 10.0)), true, false), None);
        assert!(drag.lifted().is_none());
        assert_eq!(drag.update(Some(pos2(13.0, 10.0)), false, false), None);

        drag.press("a", pos2(10.0, 10.0), pos2(8.0, 10.0));
        assert_eq!(drag.update(Some(pos2(60.0, 10.0)), true, false), None);
        assert!(drag.lifted().is_some());
        let end = drag.update(Some(pos2(60.0, 10.0)), false, false);
        assert_eq!(end, Some(("a".to_owned(), pos2(60.0, 10.0))));

        drag.press("a", pos2(10.0, 10.0), pos2(8.0, 10.0));
        drag.update(Some(pos2(60.0, 10.0)), true, false);
        drag.update(None, true, true);
        assert!(drag.lifted().is_none() && drag.moving());
        assert_eq!(drag.update(None, false, false), None);
        assert!(!drag.moving());
    }
}
