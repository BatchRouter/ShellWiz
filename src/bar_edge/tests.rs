use super::*;

const EDGES: [BarPosition; 4] = [
    BarPosition::Bottom,
    BarPosition::Top,
    BarPosition::Left,
    BarPosition::Right,
];

fn dock(edge: BarPosition, floating: bool) -> Dock {
    Dock {
        edge,
        floating,
        size: BarSize::Normal,
    }
}

fn screen() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
    Rect::from_min_max(pos2(left, top), pos2(right, bottom))
}

#[test]
fn a_full_bar_fills_its_edge_and_a_floating_one_sits_in_the_middle() {
    let full = EDGES.map(|edge| dock(edge, false).bar(screen(), 500.0));
    assert_eq!(full[0], rect(0.0, 852.0, 1440.0, 900.0));
    assert_eq!(full[1], rect(0.0, 0.0, 1440.0, 48.0));
    assert_eq!(full[2], rect(0.0, 0.0, 56.0, 900.0));
    assert_eq!(full[3], rect(1384.0, 0.0, 1440.0, 900.0));
    let floating = EDGES.map(|edge| dock(edge, true).bar(screen(), 500.0));
    assert_eq!(floating[0], rect(470.0, 844.0, 970.0, 892.0));
    assert_eq!(floating[1], rect(470.0, 8.0, 970.0, 56.0));
    assert_eq!(floating[2], rect(8.0, 200.0, 64.0, 700.0));
    assert_eq!(floating[3], rect(1376.0, 200.0, 1432.0, 700.0));
    // More than the edge holds: the gap stays at the ends as well.
    let long = dock(BarPosition::Left, true).bar(screen(), 5000.0);
    assert_eq!((long.top(), long.bottom()), (8.0, 892.0));
}

#[test]
fn everything_opens_on_the_inner_side_and_stays_on_the_screen() {
    let size = vec2(300.0, 200.0);
    for edge in EDGES {
        for floating in [false, true] {
            let dock = dock(edge, floating);
            let bar = dock.bar(screen(), 600.0);
            let room = dock.room(screen(), bar, 10.0);
            for anchor in [-50.0, 30.0, 450.0, 2000.0] {
                let panel = dock.against(room, size, anchor, 8.0);
                assert!(screen().contains_rect(panel), "{edge:?} {panel:?}");
                assert!(!panel.intersects(bar));
                assert_eq!(dock.beyond(bar, inner(dock, panel)), 10.0);
            }
            let panel = dock.against(room, size, 450.0, 8.0);
            let along = dock.along(panel.center());
            assert_eq!(along, 450.0);
            // Growing keeps the side it hangs on.
            let taller = dock.grow(panel, 260.0);
            assert_eq!(taller.height(), 260.0);
            if !dock.vertical() {
                assert_eq!(dock.beyond(bar, inner(dock, taller)), 10.0);
            }
        }
    }
}

/// The point of `panel` that is closest to the bar.
fn inner(dock: Dock, panel: Rect) -> Pos2 {
    match dock.edge {
        BarPosition::Bottom => panel.center_bottom(),
        BarPosition::Top => panel.center_top(),
        BarPosition::Left => panel.left_center(),
        BarPosition::Right => panel.right_center(),
    }
}

#[test]
fn parts_along_and_across_and_the_way_out() {
    let bottom = dock(BarPosition::Bottom, false);
    let surface = rect(0.0, 852.0, 1440.0, 900.0);
    let part = bottom.part(surface, 10.0, 40.0, 0.0, 38.0);
    assert_eq!(part, rect(10.0, 857.0, 50.0, 895.0));
    let left = dock(BarPosition::Left, false);
    let part = left.part(rect(0.0, 0.0, 56.0, 900.0), 10.0, 40.0, 0.0, 38.0);
    assert_eq!(part, rect(9.0, 10.0, 47.0, 50.0));
    assert_eq!(left.way(5.0), vec2(0.0, 5.0));
    for edge in EDGES {
        let dock = dock(edge, false);
        let bar = dock.bar(screen(), 0.0);
        let outer = bar.center() + dock.out() * 1000.0;
        assert!(dock.inward(screen(), outer) < 0.0, "{edge:?}");
        // The line of an open app is at the screen edge.
        let button = Rect::from_center_size(bar.center(), vec2(40.0, 40.0));
        let line = dock.line(button, dock.along(button.center()), 6.0, 1.0, 2.0);
        assert!(button.contains_rect(line));
        let toward = (line.center() - button.center()).dot(dock.out());
        assert_eq!(toward, 18.0, "{edge:?}");
    }
}

#[test]
fn the_window_and_the_kept_room_follow_the_edge() {
    let (screen, whole) = ([1440, 0, 2720, 800], [0, 0, 2720, 900]);
    let window = |edge| dock(edge, false).window(screen, 600);
    assert_eq!(window(BarPosition::Bottom), [1440, 200, 2720, 800]);
    assert_eq!(window(BarPosition::Top), [1440, 0, 2720, 600]);
    assert_eq!(window(BarPosition::Left), [1440, 0, 2040, 800]);
    assert_eq!(window(BarPosition::Right), [2120, 0, 2720, 800]);
    let strut = |edge| dock(edge, false).strut(screen, whole, 50);
    assert_eq!(
        strut(BarPosition::Bottom),
        [0, 0, 0, 150, 0, 0, 0, 0, 0, 0, 1440, 2719]
    );
    assert_eq!(
        strut(BarPosition::Top),
        [0, 0, 50, 0, 0, 0, 0, 0, 1440, 2719, 0, 0]
    );
    assert_eq!(
        strut(BarPosition::Left),
        [1490, 0, 0, 0, 0, 799, 0, 0, 0, 0, 0, 0]
    );
    assert_eq!(
        strut(BarPosition::Right),
        [0, 50, 0, 0, 0, 0, 0, 799, 0, 0, 0, 0]
    );
}

#[test]
fn the_choice_is_remembered_with_its_size() {
    let chosen_dock = Dock {
        edge: BarPosition::Right,
        floating: true,
        size: BarSize::Large,
    };
    choose(chosen_dock);
    assert_eq!(chosen(), chosen_dock);
    assert_eq!((chosen_dock.thickness(), chosen_dock.depth()), (64.0, 72.0));
    choose(Dock::default());
}

#[test]
fn a_floating_bar_reaches_over_its_gap_to_the_edge() {
    let bar = Rect::from_min_max(pos2(100.0, 100.0), pos2(156.0, 300.0));
    for (edge, floating, want) in [
        (BarPosition::Right, true, [100.0, 100.0, 164.0, 300.0]),
        (BarPosition::Left, true, [92.0, 100.0, 156.0, 300.0]),
        (BarPosition::Right, false, [100.0, 100.0, 156.0, 300.0]),
    ] {
        let dock = Dock {
            edge,
            floating,
            ..Dock::default()
        };
        let [left, top, right, bottom] = want;
        let want = Rect::from_min_max(pos2(left, top), pos2(right, bottom));
        assert_eq!(dock.to_edge(bar), want);
    }
}
