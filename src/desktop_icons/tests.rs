use super::*;

const CELL: Vec2 = vec2(106., 104.);

/// A display with room for so many columns and rows, at `left`.
fn screen(name: &str, left: f32, columns: f32, rows: f32) -> Screen {
    let size = vec2(CELL.x * columns, CELL.y * rows) + Vec2::splat(MARGIN * 2.);
    Screen {
        name: name.into(),
        area: Rect::from_min_size(pos2(left, 0.), size),
        primary: left == 0.,
    }
}

fn one(columns: f32, rows: f32) -> Desk {
    Desk::new(&[screen("eDP-1", 0., columns, rows)], &[], CELL)
}

fn two(columns: f32, rows: f32) -> Desk {
    let screens = [
        screen("eDP-1", 0., 4., 4.),
        screen("HDMI-1", 1000., columns, rows),
    ];
    Desk::new(&screens, &[], CELL)
}

fn keys(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn saved(display: &str, cell: Cell) -> Saved {
    Saved {
        display: display.into(),
        cell,
    }
}

#[test]
fn icons_fill_columns_around_widgets_and_keep_their_places() {
    let screens = [screen("eDP-1", 0., 3., 2.)];
    let under = Desk::new(&screens, &[], CELL).rect((0, (0, 1)));
    let desk = Desk::new(&screens, &[under], CELL);
    let mut cells = HashMap::from([("b".to_owned(), saved("", (2, 1)))]);
    let (places, added) = arrange(&keys(&["a", "b", "c"]), &mut cells, &desk);
    assert_eq!(places, [(0, (0, 0)), (0, (2, 1)), (0, (1, 0))]);
    assert!(added);
    // A new file does not move the others.
    let (places, _) = arrange(&keys(&["0", "a", "b", "c"]), &mut cells, &desk);
    assert_eq!(places, [(0, (1, 1)), (0, (0, 0)), (0, (2, 1)), (0, (1, 0))]);
    let (_, added) = arrange(&keys(&["a"]), &mut cells, &desk);
    assert!(!added);
    assert_eq!(desk.in_order(6)[4..], [(0, (2, 1)), (0, (2, 1))]);
}

#[test]
fn each_display_keeps_its_places_while_one_goes_and_comes_back() {
    let names = keys(&["a", "b", "new"]);
    let mut cells = HashMap::from([
        ("a".to_owned(), saved("", (0, 0))),
        ("b".to_owned(), saved("HDMI-1", (0, 0))),
    ]);
    // New files appear on the main display.
    let (places, _) = arrange(&names, &mut cells, &two(3., 3.));
    assert_eq!(places, [(0, (0, 0)), (1, (0, 0)), (0, (0, 1))]);
    assert_eq!(cells["new"], saved("eDP-1", (0, 1)));
    let before = cells.clone();
    // Gone: a free place on the main display, and nothing is forgotten.
    let (places, added) = arrange(&names, &mut cells, &one(4., 4.));
    assert_eq!(places, [(0, (0, 0)), (0, (1, 0)), (0, (0, 1))]);
    assert!(!added && cells == before);
    let (places, _) = arrange(&names, &mut cells, &two(3., 3.));
    assert_eq!(places[1], (1, (0, 0)));
}

#[test]
fn a_smaller_or_turned_display_shows_the_closest_place_and_remembers() {
    let names = keys(&["a"]);
    let mut cells = HashMap::from([("a".to_owned(), saved("HDMI-1", (5, 1)))]);
    for (columns, rows, shown) in [(6., 3., (5, 1)), (3., 6., (2, 1)), (2., 1., (1, 0))] {
        let (places, _) = arrange(&names, &mut cells, &two(columns, rows));
        assert_eq!(places, [(1, shown)]);
        assert_eq!(cells["a"], saved("HDMI-1", (5, 1)));
    }
}

#[test]
fn a_full_display_sends_icons_on_and_at_last_shares_a_place() {
    let mut cells = HashMap::from([
        ("a".to_owned(), saved("HDMI-1", (0, 0))),
        ("b".to_owned(), saved("HDMI-1", (0, 0))),
    ]);
    let (places, _) = arrange(&keys(&["a", "b"]), &mut cells, &two(1., 1.));
    assert_eq!(places[0], (1, (0, 0)));
    assert_eq!(places[1].0, 0);
    // No free place anywhere.
    let (places, _) = arrange(&keys(&["a", "b", "c"]), &mut cells, &one(2., 1.));
    assert_eq!(places[2], (0, (1, 0)));
    assert!(!cells.contains_key("c"));
}

#[test]
fn an_old_file_and_an_unknown_display_are_shown_on_the_main_one() {
    let mut cells = HashMap::from([
        ("old".to_owned(), saved("", (1, 1))),
        ("other".to_owned(), saved("DP-7", (2, 2))),
    ]);
    let (places, _) = arrange(&keys(&["old", "other"]), &mut cells, &two(3., 3.));
    assert_eq!(places, [(0, (1, 1)), (0, (2, 2))]);
    assert_eq!(cells["other"], saved("DP-7", (2, 2)));
}

#[test]
fn arranging_stays_on_each_display_and_leaves_absent_ones_alone() {
    let desk = two(3., 3.);
    let names = keys(&["a", "b", "away"]);
    let mut cells = HashMap::from([
        ("a".to_owned(), saved("", (2, 2))),
        ("b".to_owned(), saved("HDMI-1", (2, 2))),
        ("away".to_owned(), saved("DP-7", (2, 2))),
    ]);
    let (places, _) = arrange(&names, &mut cells, &desk);
    desk.tidy(&names, &places, &mut cells);
    assert_eq!(cells["a"], saved("eDP-1", (0, 0)));
    assert_eq!(cells["b"], saved("HDMI-1", (0, 0)));
    assert_eq!(cells["away"], saved("DP-7", (2, 2)));
}

#[test]
fn a_dragged_icon_goes_to_the_closest_free_place_on_any_display() {
    let desk = two(3., 3.);
    let used = HashSet::from([(0, (2, 1))]);
    let right = vec2(CELL.x * 2., CELL.y);
    let moved = shift(&[("a".into(), (0, (0, 0)))], used, right, &desk);
    let (x, y) = moved[0].1.cell;
    assert_eq!(x.abs_diff(2) + y.abs_diff(1), 1);
    let over = vec2(1000., 0.);
    let moved = shift(&[("a".into(), (0, (0, 0)))], HashSet::new(), over, &desk);
    assert_eq!(moved[0].1, saved("HDMI-1", (0, 0)));
    // A wiggle keeps what was saved, also for an icon that is only visiting.
    let still = shift(
        &[("a".into(), (0, (0, 0)))],
        HashSet::new(),
        vec2(3., 3.),
        &desk,
    );
    assert!(still.is_empty());
}

#[test]
fn arrow_keys_follow_the_direction() {
    let desk = one(3., 3.);
    let places = [(0, (0, 0)), (0, (1, 0)), (0, (0, 1)), (0, (2, 2))];
    let from = |spot| Some(desk.rect(spot).center());
    let way = |spot, step| nearest(from(spot), step, &places, &desk);
    assert_eq!(nearest(None, vec2(1., 0.), &places, &desk), Some(0));
    assert_eq!(way((0, (0, 0)), vec2(1., 0.)), Some(1));
    assert_eq!(way((0, (0, 0)), vec2(0., 1.)), Some(2));
    assert_eq!(way((0, (0, 0)), vec2(0., -1.)), None);
}

#[test]
fn desktop_actions_receive_the_whole_real_selection_or_nothing() {
    let item = |name: &str, origin| Item {
        entry: Entry {
            label: name.into(),
            path: Path::new("/Desktop").join(name),
            kind: Kind::File,
        },
        origin,
        mime: "text/plain".into(),
        trusted: true,
        icon: None,
        thumbnail: false,
        changed: None,
        size: 0,
    };
    let a = item("notes.txt", Origin::Desktop);
    let b = item("file with spaces", Origin::Desktop);
    let trash = item("Trash", Origin::Trash);
    let mut icons = Icons {
        items: vec![a.clone(), b.clone(), trash.clone()],
        selected: HashSet::from([a.key(), b.key()]),
        ..Default::default()
    };
    assert_eq!(
        icons.menu_paths(&b),
        [a.entry.path.clone(), b.entry.path.clone()]
    );
    let ids = |item: &Item, one| {
        actions::commands(item, one)
            .into_iter()
            .map(|(command, _)| command.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(&a, false),
        ["host.open", "host.cut", "host.copy", "host.trash"]
    );
    assert_eq!(
        ids(&a, true),
        [
            "host.open",
            "host.cut",
            "host.copy",
            "host.rename",
            "host.trash",
            "host.properties"
        ]
    );
    let mut drive = item("drive", Origin::Drive);
    drive.entry.kind = Kind::Folder;
    assert_eq!(
        ids(&drive, true),
        ["host.open", "host.paste", "host.eject", "host.properties"]
    );
    icons.items[1].trusted = false;
    assert!(icons.menu_paths(&a).is_empty());
    icons.items[1].trusted = true;
    icons.items[1].entry.kind = Kind::App;
    assert!(icons.menu_paths(&a).is_empty());
    icons.items[1].entry.kind = Kind::File;
    icons.selected.insert(trash.key());
    assert!(icons.menu_paths(&a).is_empty());
    assert!(icons.menu_paths(&trash).is_empty());
    icons.selected.clear();
    assert!(
        icons
            .menu_paths(&Item {
                trusted: false,
                ..a.clone()
            })
            .is_empty()
    );
    assert_eq!(icons.menu_paths(&a), [a.entry.path]);
}
