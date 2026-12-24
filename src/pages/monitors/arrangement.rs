//! Where the displays sit: sizes, snapping and lining up.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Area {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) w: i32,
    pub(super) h: i32,
}

impl Area {
    pub(super) fn right(self) -> i32 {
        self.x + self.w
    }
    pub(super) fn bottom(self) -> i32 {
        self.y + self.h
    }
    fn overlaps(self, other: Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

/// How much of the desktop one display covers.
pub(super) fn size(state: &State, index: usize, item: &Item) -> (i32, i32) {
    let mode = &state.monitors[index].modes[item.mode];
    let (mut w, mut h) = (mode.width, mode.height);
    if item.transform % 2 == 1 {
        (w, h) = (h, w);
    }
    if state.scaled_positions {
        let part = |length: i32| (f64::from(length) / item.scale).round() as i32;
        (w, h) = (part(w), part(h));
    }
    (w, h)
}

pub(super) fn area(state: &State, draft: &[Item], index: usize) -> Area {
    let item = &draft[index];
    let (w, h) = size(state, index, item);
    Area {
        x: item.x,
        y: item.y,
        w,
        h,
    }
}

/// The free place nearest to `desired` where a display of this size touches
/// another one along an edge. Edges closer than `near` line up.
pub(super) fn snap(
    size: (i32, i32),
    desired: (i32, i32),
    others: &[Area],
    near: i32,
) -> (i32, i32) {
    let (w, h) = size;
    let line_up = |wanted: i32, length: i32, start: i32, end: i32| {
        [start, end - length]
            .into_iter()
            .find(|edge| (edge - wanted).abs() <= near)
            .unwrap_or(wanted)
    };
    let mut places = Vec::new();
    for other in others {
        // Some of the two edges must be shared, a corner is not enough.
        let shared_x = w.min(other.w) / 10;
        let shared_y = h.min(other.h) / 10;
        let mut ys = vec![line_up(desired.1, h, other.y, other.bottom())];
        let mut xs = vec![line_up(desired.0, w, other.x, other.right())];
        for third in others {
            ys.extend([third.bottom(), third.y - h]);
            xs.extend([third.right(), third.x - w]);
        }
        for y in ys {
            let y = y.clamp(other.y - h + shared_y, other.bottom() - shared_y);
            places.extend([(other.x - w, y), (other.right(), y)]);
        }
        for x in xs {
            let x = x.clamp(other.x - w + shared_x, other.right() - shared_x);
            places.extend([(x, other.y - h), (x, other.bottom())]);
        }
    }
    let square = |place: &(i32, i32)| {
        let (x, y) = (
            i64::from(place.0 - desired.0),
            i64::from(place.1 - desired.1),
        );
        x * x + y * y
    };
    places
        .into_iter()
        .filter(|&(x, y)| {
            let area = Area { x, y, w, h };
            !others.iter().any(|other| area.overlaps(*other))
        })
        .min_by_key(square)
        .unwrap_or((0, 0))
}

/// New places after sizes changed. Each display stays on the same side of its
/// neighbour.
fn reflow(old: &[Area], sizes: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut order: Vec<usize> = (0..old.len()).collect();
    order.sort_by_key(|&index| (old[index].x, old[index].y));
    let mut placed: Vec<(usize, Area)> = Vec::new();
    for index in order {
        let (w, h) = sizes[index];
        let this = old[index];
        let near = placed.iter().min_by_key(|(other, _)| {
            let other = old[*other];
            let apart = |a: i32, b: i32, c: i32, d: i32| (c - b).max(a - d).max(0);
            apart(this.x, this.right(), other.x, other.right())
                + apart(this.y, this.bottom(), other.y, other.bottom())
        });
        let (x, y) = match near {
            None => (this.x, this.y),
            Some(&(other, new)) => {
                let was = old[other];
                // Equal edges stay equal. Otherwise the offset along the edge stays.
                let beside = || {
                    if this.y == was.y {
                        new.y
                    } else if this.bottom() == was.bottom() {
                        new.bottom() - h
                    } else {
                        new.y + this.y - was.y
                    }
                };
                let stacked = || {
                    if this.x == was.x {
                        new.x
                    } else if this.right() == was.right() {
                        new.right() - w
                    } else {
                        new.x + this.x - was.x
                    }
                };
                let wanted = if this.x >= was.right() {
                    (new.right(), beside())
                } else if this.right() <= was.x {
                    (new.x - w, beside())
                } else if this.y >= was.bottom() {
                    (stacked(), new.bottom())
                } else {
                    (stacked(), new.y - h)
                };
                let others: Vec<Area> = placed.iter().map(|(_, area)| *area).collect();
                snap((w, h), wanted, &others, 0)
            }
        };
        placed.push((index, Area { x, y, w, h }));
    }
    placed.sort_by_key(|(index, _)| *index);
    placed.into_iter().map(|(_, a)| (a.x, a.y)).collect()
}

/// Positions start at 0,0.
pub(super) fn normalize(draft: &mut [Item]) {
    let on = || draft.iter().filter(|item| item.on);
    let (Some(left), Some(top)) = (on().map(|i| i.x).min(), on().map(|i| i.y).min()) else {
        return;
    };
    for item in draft.iter_mut().filter(|item| item.on) {
        item.x -= left;
        item.y -= top;
    }
}

/// Closes gaps and removes overlaps after `draft` changed from `before`.
pub(super) fn settle(state: &State, before: &[Item], draft: &mut [Item]) {
    let groups = groups(draft);
    let old: Vec<Area> = groups
        .iter()
        .map(|members| {
            let index = members[0];
            let was = if before[index].on {
                &before[index]
            } else {
                &draft[index]
            };
            let (w, h) = size(state, index, was);
            Area {
                x: draft[index].x,
                y: draft[index].y,
                w,
                h,
            }
        })
        .collect();
    let sizes: Vec<_> = groups
        .iter()
        .map(|members| size(state, members[0], &draft[members[0]]))
        .collect();
    for (members, (x, y)) in groups.iter().zip(reflow(&old, &sizes)) {
        for &index in members {
            (draft[index].x, draft[index].y) = (x, y);
        }
    }
    normalize(draft);
}

/// Moves one display to a place the person pointed at.
pub(super) fn place(
    state: &State,
    draft: &mut [Item],
    index: usize,
    desired: (i32, i32),
    near: i32,
) {
    let members = group_of(draft, index);
    let others: Vec<Area> = groups(draft)
        .into_iter()
        .filter(|group| !group.contains(&index))
        .map(|group| area(state, draft, group[0]))
        .collect();
    let (x, y) = snap(size(state, index, &draft[index]), desired, &others, near);
    for member in members {
        (draft[member].x, draft[member].y) = (x, y);
    }
}

/// An arrow key: the next place in that direction, if there is one. A place
/// straight ahead wins over one that also moves sideways.
pub(super) fn nudge(state: &State, draft: &mut [Item], index: usize, (dx, dy): (i32, i32)) {
    let start = area(state, draft, index);
    for straight in [true, false] {
        for steps in 1..=64 {
            let mut moved = draft.to_vec();
            let desired = (
                start.x + dx * steps * (start.w / 8),
                start.y + dy * steps * (start.h / 8),
            );
            place(state, &mut moved, index, desired, 0);
            let (x, y) = (moved[index].x - start.x, moved[index].y - start.y);
            let sideways = x * dy + y * dx;
            if x * dx + y * dy > 0 && (!straight || sideways == 0) {
                draft.clone_from_slice(&moved);
                normalize(draft);
                return;
            }
        }
    }
}
