//! Windows that were put beside each other come back together: choosing one in
//! Alt+Tab or in the taskbar also brings the others to the front.

use std::time::Instant;

use crate::{
    layout::Area,
    messages::Role,
    motion::Motion,
    state::State,
    windows::{Managed, Mode},
};

/// Edges that touch, or almost, are beside each other.
const TOUCH: i32 = 4;

fn beside(a: Area, b: Area) -> bool {
    a.intersection(b)
        .is_none_or(|both| both.size.w <= TOUCH || both.size.h <= TOUCH)
}

/// Which of these are with the last one: those that were put into a place, too,
/// and can be seen. The list goes from the back to the front.
fn partners(windows: &[(Area, bool)]) -> Vec<usize> {
    let Some(((own, true), others)) = windows.split_last() else {
        return Vec::new();
    };
    let seen = |index: usize| {
        let mut above = others[index + 1..].iter();
        above.all(|(area, _)| beside(*area, others[index].0))
    };
    let mut found: Vec<usize> = Vec::new();
    for (index, (area, fits)) in others.iter().enumerate().rev() {
        if *fits && beside(*area, *own) && seen(index) {
            found.push(index);
        }
    }
    found
}

impl Managed {
    /// It was put into a place, and is still there.
    fn in_place(&self) -> bool {
        self.mode == Mode::Normal && self.before.is_some() && self.role == Role::App
    }

    fn goal_area(&self) -> Area {
        self.outer_of(self.goal.map_or(self.area, |goal| goal.area))
    }
}

impl State {
    /// A window was put into a place. The ones beside it belong to it now.
    pub fn put_together(&mut self, index: usize) {
        let own = &self.windows[index];
        let monitor = self.monitor_of(own.goal_area());
        let near = |managed: &Managed| {
            managed.visible()
                && managed.role == Role::App
                && self.monitor_of(managed.goal_area()) == monitor
        };
        let mut order: Vec<usize> = (0..self.windows.len())
            .filter(|other| *other != index && near(&self.windows[*other]))
            .collect();
        order.push(index);
        let areas: Vec<_> = order
            .iter()
            .map(|index| &self.windows[*index])
            .map(|managed| (managed.goal_area(), managed.in_place()))
            .collect();
        let found = partners(&areas);
        let old = self.windows[index].group.take();
        if !found.is_empty() {
            self.next_id += 1;
            let group = Some(self.next_id);
            self.windows[index].group = group;
            for partner in found {
                self.windows[order[partner]].group = group;
            }
        }
        self.leave_alone(old);
    }

    /// A group of one is none.
    fn leave_alone(&mut self, group: Option<u64>) {
        let mut left = self
            .windows
            .iter_mut()
            .filter(|managed| group.is_some() && managed.group == group);
        if let (Some(last), None) = (left.next(), left.next()) {
            last.group = None;
        }
    }

    /// It was minimized by itself, so it does not come back with the others.
    pub fn part_ways(&mut self, index: usize) {
        let group = self.windows[index].group.take();
        self.leave_alone(group);
    }

    /// Chooses a window, and brings those that belong to it.
    pub fn choose(&mut self, index: usize) {
        let own = &self.windows[index];
        let (window, group, workspace) = (own.window.clone(), own.group, own.workspace);
        let own_place = own.in_place();
        let ids: Vec<u64> = self
            .windows
            .iter()
            .filter(|other| {
                let same = other.group == group && other.workspace == workspace;
                same && other.window != window && other.in_place()
            })
            .map(|other| other.id)
            .collect();
        for id in ids.into_iter().filter(|_| own_place && group.is_some()) {
            let Some(index) = self.windows.iter().position(|other| other.id == id) else {
                continue;
            };
            let mut managed = self.windows.remove(index);
            if managed.minimized {
                managed.minimized = false;
                managed.motion = Some(Motion::out_of(Instant::now(), self.button_of(&managed)));
            }
            if let (Some(surface), Some(xwm)) = (managed.window.x11_surface(), &mut self.xwm) {
                let _ = xwm.raise_window(surface);
            }
            self.windows.push(managed);
        }
        self.activate(Some(window));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: i32, w: i32) -> Area {
        Area::new((x, 0).into(), (w, 600).into())
    }

    #[test]
    fn halves_beside_each_other_belong_together() {
        let (left, right) = (area(0, 640), area(640, 640));
        assert_eq!(partners(&[(left, true), (right, true)]), [0]);
        // One that is only open, and one in the same half, do not.
        assert!(partners(&[(left, false), (right, true)]).is_empty());
        assert!(partners(&[(right, true), (right, true)]).is_empty());
        assert!(partners(&[(left, true), (right, false)]).is_empty());
    }

    #[test]
    fn a_window_that_is_covered_does_not_come_along() {
        let (left, right) = (area(0, 640), area(640, 640));
        let floating = area(100, 300);
        let windows = [(left, true), (floating, false), (right, true)];
        assert!(partners(&windows).is_empty());
        // The newer one in that half is meant.
        let windows = [(left, true), (left, true), (right, true)];
        assert_eq!(partners(&windows), [1]);
    }

    #[test]
    fn three_in_a_row_are_one_group() {
        let thirds = [area(0, 400), area(400, 400), area(800, 400)];
        let windows = thirds.map(|area| (area, true));
        assert_eq!(partners(&windows), [1, 0]);
    }
}
