//! What the person wants each display to do, and the plan made from it.

use super::*;

/// What the person wants one connected display to do. They are kept in the
/// order of the state's monitors.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Item {
    pub(super) on: bool,
    /// Displays at the same place show the same picture.
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) mode: usize,
    pub(super) scale: f64,
    pub(super) transform: u32,
    pub(super) primary: bool,
    pub(super) underscan: bool,
}

pub(super) fn preferred(monitor: &Monitor) -> usize {
    monitor
        .modes
        .iter()
        .position(|mode| mode.preferred)
        .unwrap_or(0)
}

pub(super) fn draft_of(state: &State) -> Vec<Item> {
    state
        .monitors
        .iter()
        .map(|monitor| {
            let current = monitor.modes.iter().position(|mode| mode.current);
            let logical = state
                .logical
                .iter()
                .find(|logical| logical.monitors.contains(&monitor.ids))
                .filter(|_| current.is_some());
            let mode = current.unwrap_or_else(|| preferred(monitor));
            Item {
                on: logical.is_some(),
                x: logical.map_or(0, |logical| logical.x),
                y: logical.map_or(0, |logical| logical.y),
                mode,
                scale: logical.map_or(1., |logical| logical.scale),
                transform: logical.map_or(0, |logical| logical.transform),
                primary: logical.is_some_and(|logical| logical.primary),
                underscan: monitor.underscan.unwrap_or_default(),
            }
        })
        .collect()
}

pub(super) fn plan_of(state: &State, draft: &[Item]) -> Plan {
    let groups = groups(draft)
        .into_iter()
        .map(|members| {
            let first = &draft[members[0]];
            Group {
                x: first.x,
                y: first.y,
                scale: first.scale,
                transform: first.transform,
                primary: first.primary,
                outputs: members
                    .iter()
                    .map(|&index| {
                        let monitor = &state.monitors[index];
                        Output {
                            ids: monitor.ids.clone(),
                            mode: monitor.modes[draft[index].mode].id.clone(),
                            underscan: monitor.underscan.map(|_| draft[index].underscan),
                            color_mode: monitor.color_mode,
                            rgb_range: monitor.rgb_range,
                        }
                    })
                    .collect(),
            }
        })
        .collect();
    Plan {
        groups,
        layout_mode: state.layout_mode,
    }
}

/// The displays that are on, together where they show the same picture.
pub(super) fn groups(draft: &[Item]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (index, item) in draft.iter().enumerate().filter(|(_, item)| item.on) {
        match groups
            .iter_mut()
            .find(|group| (draft[group[0]].x, draft[group[0]].y) == (item.x, item.y))
        {
            Some(group) => group.push(index),
            None => groups.push(vec![index]),
        }
    }
    groups
}

pub(super) fn group_of(draft: &[Item], index: usize) -> Vec<usize> {
    groups(draft)
        .into_iter()
        .find(|group| group.contains(&index))
        .unwrap_or_else(|| vec![index])
}

pub(super) fn mirrored(draft: &[Item]) -> bool {
    let groups = groups(draft);
    groups.len() == 1 && groups[0].len() > 1
}

/// Why nothing changed, in plain words.
pub(super) fn refusal(reason: &str) -> &'static str {
    let has = |part: &str| reason.contains(part);
    if has("not adjacent") {
        "The displays must touch each other."
    } else if has("overlap") {
        "The displays must not cover each other."
    } else if has("scales must be identical") {
        "All displays must use the same scale."
    } else if has("Scale") && has("not valid") {
        "This scale does not work at this resolution."
    } else if has("displays changed") {
        "The displays changed, so nothing was applied."
    } else {
        "The system did not accept this layout."
    }
}
