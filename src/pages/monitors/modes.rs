//! Resolution, rate, scale, mirroring and the usual layout.

use super::*;

pub(super) fn pixels(mode: &Mode) -> (i32, i32) {
    (mode.width, mode.height)
}

/// Picture sizes that every one of these displays has, the largest first.
pub(super) fn resolutions(state: &State, members: &[usize]) -> Vec<(i32, i32)> {
    let Some((&first, rest)) = members.split_first() else {
        return Vec::new();
    };
    let mut found: Vec<_> = state.monitors[first]
        .modes
        .iter()
        .map(pixels)
        .filter(|size| {
            rest.iter().all(|&index| {
                let modes = &state.monitors[index].modes;
                modes.iter().any(|mode| pixels(mode) == *size)
            })
        })
        .collect();
    found.sort_by_key(|&(w, h)| (-(i64::from(w) * i64::from(h)), -w));
    found.dedup();
    found
}

pub(super) fn hertz(refresh: f64) -> String {
    let text = format!("{refresh:.2}");
    format!("{} Hz", text.trim_end_matches('0').trim_end_matches('.'))
}

/// The modes of this size, one for each refresh rate as shown, fastest first.
pub(super) fn rates(monitor: &Monitor, size: (i32, i32), current: usize) -> Vec<usize> {
    let mut found: Vec<usize> = (0..monitor.modes.len())
        .filter(|&index| pixels(&monitor.modes[index]) == size)
        .collect();
    // Among equal rates the chosen mode wins, then one that is not interlaced.
    found.sort_by(|&a, &b| {
        let (one, two) = (&monitor.modes[a], &monitor.modes[b]);
        two.refresh
            .total_cmp(&one.refresh)
            .then((a != current).cmp(&(b != current)))
            .then(one.interlaced.cmp(&two.interlaced))
    });
    found.dedup_by_key(|index| hertz(monitor.modes[*index].refresh));
    found
}

/// The mode of this size closest to the wanted refresh rate, or the fastest.
pub(super) fn mode_for(monitor: &Monitor, size: (i32, i32), refresh: Option<f64>) -> Option<usize> {
    let score = |index: &usize| {
        let mode = &monitor.modes[*index];
        let apart = refresh.map_or(-mode.refresh, |wanted| (mode.refresh - wanted).abs());
        (mode.interlaced, apart)
    };
    rates(monitor, size, usize::MAX).into_iter().min_by(|a, b| {
        let (a, b) = (score(a), score(b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    })
}

pub(super) fn same_scale(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn nearest(scales: &[f64], wanted: f64) -> f64 {
    scales
        .iter()
        .copied()
        .min_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()))
        .unwrap_or(wanted)
}

/// The displays whose scale changes together with this one.
fn scaled_together(state: &State, draft: &[Item], index: usize) -> Vec<usize> {
    let mut members = group_of(draft, index);
    if state.one_scale {
        members = (0..draft.len())
            .filter(|&other| draft[other].on || other == index)
            .collect();
    }
    members
}

/// The scales every display that changes with this one can show.
pub(super) fn scales(state: &State, draft: &[Item], index: usize) -> Vec<f64> {
    let list = |member: usize| &state.monitors[member].modes[draft[member].mode].scales;
    let members = scaled_together(state, draft, index);
    list(index)
        .iter()
        .copied()
        .filter(|&scale| {
            members
                .iter()
                .all(|&member| list(member).iter().any(|&s| same_scale(s, scale)))
        })
        .collect()
}

/// Gives this display, and those tied to it, the closest scale they all have.
pub(super) fn set_scale(state: &State, draft: &mut [Item], index: usize, wanted: f64) {
    let scale = nearest(&scales(state, draft, index), wanted);
    for member in scaled_together(state, draft, index) {
        draft[member].scale = scale;
    }
}

pub(super) fn set_resolution(state: &State, draft: &mut [Item], index: usize, size: (i32, i32)) {
    for member in group_of(draft, index) {
        let monitor = &state.monitors[member];
        let refresh = monitor.modes[draft[member].mode].refresh;
        if let Some(mode) = mode_for(monitor, size, Some(refresh)) {
            draft[member].mode = mode;
        }
    }
    set_scale(state, draft, index, draft[index].scale);
}

pub(super) fn set_main(draft: &mut [Item], index: usize) {
    let members = group_of(draft, index);
    for (other, item) in draft.iter_mut().enumerate() {
        item.primary = members.contains(&other);
    }
}

/// The last display that is on stays on.
pub(super) fn set_on(state: &State, draft: &mut [Item], index: usize, on: bool) {
    let count = draft.iter().filter(|item| item.on).count();
    if on == draft[index].on || (!on && count < 2) {
        return;
    }
    if on {
        let right = (0..draft.len())
            .filter(|&other| draft[other].on)
            .map(|other| area(state, draft, other).right())
            .max()
            .unwrap_or(0);
        let scale = draft
            .iter()
            .find(|item| item.on)
            .map_or(1., |item| item.scale);
        let item = &mut draft[index];
        item.on = true;
        item.primary = false;
        item.transform = 0;
        item.mode = preferred(&state.monitors[index]);
        (item.x, item.y) = (right, 0);
        set_scale(state, draft, index, scale);
    } else {
        draft[index].on = false;
        if std::mem::take(&mut draft[index].primary)
            && let Some(next) = draft.iter().position(|item| item.on)
        {
            set_main(draft, next);
        }
    }
}

/// Every display shows the same picture. False when they share no size.
pub(super) fn mirror(state: &State, draft: &mut [Item]) -> bool {
    let all: Vec<usize> = (0..draft.len()).collect();
    let Some(&size) = resolutions(state, &all).first() else {
        return false;
    };
    let lead = draft.iter().position(|item| item.primary).unwrap_or(0);
    let (scale, transform) = (draft[lead].scale, draft[lead].transform);
    for (monitor, item) in state.monitors.iter().zip(draft.iter_mut()) {
        item.on = true;
        (item.x, item.y) = (0, 0);
        item.transform = transform;
        item.primary = true;
        item.mode = mode_for(monitor, size, None).unwrap_or(item.mode);
    }
    set_scale(state, draft, lead, scale);
    true
}

/// Side by side, the main display first.
fn line_up(state: &State, draft: &mut [Item]) {
    let mut order: Vec<usize> = (0..draft.len()).filter(|&i| draft[i].on).collect();
    order.sort_by_key(|&index| !draft[index].primary);
    let mut right = 0;
    for index in order {
        (draft[index].x, draft[index].y) = (right, 0);
        right += size(state, index, &draft[index]).0;
    }
}

pub(super) fn extend(state: &State, draft: &mut [Item]) {
    let lead = draft.iter().position(|item| item.primary).unwrap_or(0);
    let scale = draft[lead].scale;
    for (monitor, item) in state.monitors.iter().zip(draft.iter_mut()) {
        item.mode = preferred(monitor);
    }
    // Each one is alone now, so only one of them is the main display.
    for (index, item) in draft.iter_mut().enumerate() {
        item.primary = index == lead;
        (item.x, item.y) = (index as i32, 0);
    }
    for index in 0..draft.len() {
        set_scale(state, draft, index, scale);
    }
    line_up(state, draft);
}

/// Preferred sizes at 100 %, side by side.
pub(super) fn defaults(state: &State, draft: &[Item]) -> Vec<Item> {
    let main = draft
        .iter()
        .position(|item| item.primary)
        .or_else(|| state.monitors.iter().position(|monitor| monitor.builtin))
        .unwrap_or(0);
    let mut result: Vec<Item> = state
        .monitors
        .iter()
        .enumerate()
        .map(|(index, monitor)| Item {
            on: true,
            x: index as i32,
            y: 0,
            mode: preferred(monitor),
            scale: 1.,
            transform: 0,
            primary: index == main,
            underscan: false,
        })
        .collect();
    for index in 0..result.len() {
        set_scale(state, &mut result, index, 1.);
    }
    line_up(state, &mut result);
    result
}
