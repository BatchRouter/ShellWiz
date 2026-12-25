use super::*;

fn mode(width: i32, height: i32, refresh: f64, scales: &[f64]) -> Mode {
    Mode {
        id: format!("{width}x{height}@{refresh}"),
        width,
        height,
        refresh,
        scales: scales.to_vec(),
        preferred: false,
        current: false,
        interlaced: false,
    }
}

fn monitor(name: &str, mut modes: Vec<Mode>) -> Monitor {
    modes[0].preferred = true;
    modes[0].current = true;
    Monitor {
        ids: (name.into(), "V".into(), "P".into(), name.into()),
        name: name.into(),
        builtin: false,
        modes,
        underscan: None,
        color_mode: None,
        rgb_range: None,
    }
}

/// A laptop panel with a smaller screen to its right.
fn two() -> State {
    let big = monitor(
        "A",
        vec![
            mode(1920, 1080, 60., &[1., 2.]),
            mode(1280, 720, 60., &[1.]),
            mode(1920, 1080, 48., &[1., 2.]),
        ],
    );
    let small = monitor(
        "B",
        vec![
            mode(1600, 900, 75., &[1., 1.25]),
            mode(1280, 720, 60., &[1.]),
            mode(1280, 720, 75., &[1.]),
        ],
    );
    let logical = |x, primary, monitor: &Monitor| native::Logical {
        x,
        y: 0,
        scale: 1.,
        transform: 0,
        primary,
        monitors: vec![monitor.ids.clone()],
    };
    State {
        logical: vec![logical(0, true, &big), logical(1920, false, &small)],
        monitors: vec![big, small],
        scaled_positions: false,
        one_scale: true,
        can_mirror: true,
        layout_mode: None,
        trial: false,
    }
}

fn places(draft: &[Item]) -> Vec<(i32, i32)> {
    draft.iter().map(|item| (item.x, item.y)).collect()
}

#[test]
fn a_dragged_display_snaps_to_an_edge_without_overlap() {
    let others = [Area {
        x: 0,
        y: 0,
        w: 1920,
        h: 1080,
    }];
    let at = |desired| snap((1600, 900), desired, &others, 40);
    assert_eq!(at((-1500, 10)), (-1600, 0));
    assert_eq!(at((1900, 200)), (1920, 180));
    assert_eq!(at((250, 1000)), (250, 1080));
    // Far away still touches by more than a corner.
    assert_eq!(at((5000, 5000)).1, 1080 - 90);
    assert_eq!(snap((10, 10), (7, 7), &[], 1), (0, 0));
}

#[test]
fn dragging_to_the_left_moves_the_start_to_zero() {
    let state = two();
    let mut draft = draft_of(&state);
    place(&state, &mut draft, 1, (-1700, 0), 20);
    normalize(&mut draft);
    assert_eq!(places(&draft), [(1600, 0), (0, 0)]);
}

#[test]
fn arrows_move_to_the_other_side_and_along_an_edge() {
    let state = two();
    let mut draft = draft_of(&state);
    nudge(&state, &mut draft, 1, (-1, 0));
    assert_eq!(places(&draft), [(1600, 0), (0, 0)]);
    nudge(&state, &mut draft, 1, (0, 1));
    assert!(draft[1].y > 0 && draft[1].x == 0);
}

#[test]
fn a_smaller_or_turned_display_leaves_no_gap() {
    let state = two();
    let before = draft_of(&state);
    let mut draft = before.clone();
    set_resolution(&state, &mut draft, 0, (1280, 720));
    settle(&state, &before, &mut draft);
    assert_eq!(places(&draft), [(0, 0), (1280, 0)]);
    let before = draft.clone();
    draft[0].transform = 1;
    settle(&state, &before, &mut draft);
    assert_eq!(places(&draft), [(0, 0), (720, 0)]);
}

#[test]
fn scaled_positions_count_scaled_sizes() {
    let mut state = two();
    state.scaled_positions = true;
    let mut draft = draft_of(&state);
    draft[0].scale = 2.;
    assert_eq!(size(&state, 0, &draft[0]), (960, 540));
}

#[test]
fn choices_follow_the_modes_of_the_display() {
    let state = two();
    assert_eq!(resolutions(&state, &[0]), [(1920, 1080), (1280, 720)]);
    assert_eq!(rates(&state.monitors[0], (1920, 1080), 0), [0, 2]);
    assert_eq!(mode_for(&state.monitors[1], (1280, 720), None), Some(2));
    assert_eq!(
        mode_for(&state.monitors[1], (1280, 720), Some(60.)),
        Some(1)
    );
    assert_eq!(hertz(60.020423), "60.02 Hz");
    assert_eq!(hertz(120.), "120 Hz");
    // One scale for all: only what both have.
    let mut draft = draft_of(&state);
    assert_eq!(scales(&state, &draft, 0), [1.]);
    set_on(&state, &mut draft, 1, false);
    assert_eq!(scales(&state, &draft, 0), [1., 2.]);
    set_scale(&state, &mut draft, 0, 1.9);
    assert_eq!(draft[0].scale, 2.);
}

#[test]
fn mirroring_uses_the_largest_common_size() {
    let state = two();
    let mut draft = draft_of(&state);
    assert!(mirror(&state, &mut draft));
    assert!(mirrored(&draft));
    assert_eq!((draft[0].mode, draft[1].mode), (1, 2));
    let plan = plan_of(&state, &draft);
    assert_eq!(plan.groups.len(), 1);
    assert_eq!(plan.groups[0].outputs.len(), 2);
    assert!(plan.groups[0].primary);
    extend(&state, &mut draft);
    assert_eq!(places(&draft), [(0, 0), (1920, 0)]);
    assert!(draft[0].primary && !draft[1].primary);
}

#[test]
fn the_last_display_stays_on_and_the_main_one_moves() {
    let state = two();
    let mut draft = draft_of(&state);
    set_on(&state, &mut draft, 0, false);
    assert!(!draft[0].on && draft[1].primary);
    set_on(&state, &mut draft, 1, false);
    assert!(draft[1].on);
    let before = draft.clone();
    set_on(&state, &mut draft, 0, true);
    settle(&state, &before, &mut draft);
    assert_eq!(places(&draft), [(1600, 0), (0, 0)]);
}

#[test]
fn defaults_are_preferred_sizes_with_the_main_display_first() {
    let state = two();
    let mut draft = draft_of(&state);
    set_main(&mut draft, 1);
    draft[0].mode = 1;
    draft[0].transform = 2;
    let reset = defaults(&state, &draft);
    assert_eq!((reset[0].mode, reset[0].transform), (0, 0));
    assert_eq!(places(&reset), [(1600, 0), (0, 0)]);
}

#[test]
fn a_refusal_is_told_in_plain_words() {
    assert_eq!(
        refusal("Logical monitors not adjacent"),
        "The displays must touch each other."
    );
    assert_eq!(
        refusal("Scale 1.5 not valid for resolution 800x600"),
        "This scale does not work at this resolution."
    );
    assert_eq!(
        refusal("GDBus.Error: something internal"),
        "The system did not accept this layout."
    );
}
