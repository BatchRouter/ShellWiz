//! The displays of our own window manager, in the words of the page.

use super::{Ids, Logical, Mode, Monitor, Plan, State};
use crate::wm::ours::messages::{Arranged, Display, Shape};

const SCALES: [f64; 9] = [1., 1.25, 1.5, 1.75, 2., 2.25, 2.5, 3., 4.];
/// The least room that a larger scale leaves.
const LEAST: [f64; 2] = [800., 480.];

fn ids(display: &Display) -> Ids {
    (
        display.name.clone(),
        display.maker.clone(),
        display.model.clone(),
        display.serial.clone(),
    )
}

fn name(display: &Display) -> String {
    if display.builtin {
        return "Built-in display".into();
    }
    let mut names = [&display.model, &display.maker, &display.name].into_iter();
    names
        .find(|name| !name.is_empty())
        .cloned()
        .unwrap_or_default()
}

fn id([width, height, refresh]: Shape) -> String {
    format!("{width}x{height}@{refresh}")
}

fn shape(id: &str) -> Option<Shape> {
    let (size, refresh) = id.split_once('@')?;
    let (width, height) = size.split_once('x')?;
    let [width, height, refresh] = [width, height, refresh].map(|part| part.parse().ok());
    Some([width?, height?, refresh?])
}

pub(super) fn state(all: &[Display], trial: bool) -> State {
    let monitors = all.iter().map(|display| {
        let now = display.now.as_ref().map(|now| now.shape);
        let modes = display.shapes.iter().enumerate().map(|(index, shape)| {
            let [width, height, refresh] = *shape;
            let (long, short) = (f64::from(width.max(height)), f64::from(width.min(height)));
            let fits =
                |scale: &f64| *scale <= 1. || long / scale >= LEAST[0] && short / scale >= LEAST[1];
            Mode {
                id: id(*shape),
                width,
                height,
                refresh: f64::from(refresh) / 1000.,
                scales: SCALES.into_iter().filter(fits).collect(),
                preferred: index == display.preferred,
                current: now == Some(*shape),
                interlaced: false,
            }
        });
        Monitor {
            ids: ids(display),
            name: name(display),
            builtin: display.builtin,
            modes: modes.collect(),
            underscan: None,
            color_mode: None,
            rgb_range: None,
        }
    });
    let mut logical: Vec<Logical> = Vec::new();
    for display in all {
        let Some(now) = &display.now else { continue };
        let [x, y] = now.at;
        // Two at the same place show the same picture.
        if let Some(same) = logical
            .iter_mut()
            .find(|other| (other.x, other.y) == (x, y))
        {
            same.monitors.push(ids(display));
            same.primary |= now.primary;
            continue;
        }
        logical.push(Logical {
            x,
            y,
            scale: now.scale,
            transform: now.turn.into(),
            primary: now.primary,
            monitors: vec![ids(display)],
        });
    }
    State {
        monitors: monitors
            .filter(|monitor| !monitor.modes.is_empty())
            .collect(),
        logical,
        scaled_positions: true,
        one_scale: false,
        can_mirror: true,
        layout_mode: None,
        trial,
    }
}

pub(super) fn wanted(plan: &Plan) -> Result<Vec<Arranged>, String> {
    let mut all = Vec::new();
    for group in &plan.groups {
        for (index, output) in group.outputs.iter().enumerate() {
            all.push(Arranged {
                name: output.ids.0.clone(),
                shape: shape(&output.mode).ok_or("The displays changed.")?,
                at: [group.x, group.y],
                scale: group.scale,
                turn: group.transform as u8,
                primary: group.primary && index == 0,
            });
        }
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::super::{Group, Output};
    use super::*;

    fn displays() -> Vec<Display> {
        let now = Arranged {
            name: "eDP-1".into(),
            shape: [1920, 1080, 59_950],
            at: [0, 0],
            scale: 1.25,
            turn: 0,
            primary: true,
        };
        vec![
            Display {
                name: "eDP-1".into(),
                builtin: true,
                shapes: vec![[1920, 1080, 59_950], [800, 600, 60_000]],
                now: Some(now),
                ..Display::default()
            },
            Display {
                name: "DP-1".into(),
                model: "Desk 27".into(),
                shapes: vec![[2560, 1440, 60_000]],
                ..Display::default()
            },
        ]
    }

    #[test]
    fn the_page_sees_what_is_plugged_in() {
        let state = state(&displays(), true);
        assert!(state.trial && state.scaled_positions);
        let [builtin, desk] = &state.monitors[..] else {
            panic!("two displays");
        };
        assert_eq!(
            (builtin.name.as_str(), desk.name.as_str()),
            ("Built-in display", "Desk 27")
        );
        assert!(builtin.modes[0].current && builtin.modes[0].preferred);
        assert_eq!(builtin.modes[0].scales, [1., 1.25, 1.5, 1.75, 2., 2.25]);
        assert_eq!(builtin.modes[1].scales, [1.]);
        assert!(!desk.modes[0].current);
        assert_eq!(state.logical.len(), 1);
        assert_eq!(
            (state.logical[0].scale, state.logical[0].primary),
            (1.25, true)
        );
    }

    #[test]
    fn a_plan_becomes_a_layout() {
        let output = |name: &str, mode: &str| Output {
            ids: (name.into(), String::new(), String::new(), String::new()),
            mode: mode.into(),
            underscan: None,
            color_mode: None,
            rgb_range: None,
        };
        let mut plan = Plan {
            groups: vec![Group {
                x: 5,
                y: 6,
                scale: 2.,
                transform: 1,
                primary: true,
                outputs: vec![
                    output("A", "1920x1080@59950"),
                    output("B", "1920x1080@60000"),
                ],
            }],
            layout_mode: None,
        };
        let all = wanted(&plan).unwrap();
        assert_eq!(
            (all[0].shape, all[0].at, all[0].turn),
            ([1920, 1080, 59_950], [5, 6], 1)
        );
        assert!(all[0].primary && !all[1].primary);
        plan.groups[0].outputs[0].mode = "large".into();
        assert!(wanted(&plan).is_err());
    }
}
