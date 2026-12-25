use super::*;

const CELL: Vec2 = vec2(106., 104.);

fn grid(columns: f32, rows: f32) -> Grid {
    let size = vec2(CELL.x * columns, CELL.y * rows) + Vec2::splat(MARGIN * 2.);
    Grid::new(Rect::from_min_size(Pos2::ZERO, size), &[], CELL)
}

fn keys(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn icons_fill_columns_around_widgets_and_keep_their_places() {
    let mut grid = grid(3., 2.);
    grid.taken = vec![grid.rect((0, 1))];
    let mut cells = HashMap::from([("b".to_owned(), (2, 1))]);
    let (places, added) = arrange(&keys(&["a", "b", "c"]), &mut cells, &grid);
    assert_eq!(places, [(0, 0), (2, 1), (1, 0)]);
    assert!(added);
    // A new file does not move the others.
    let (places, _) = arrange(&keys(&["0", "a", "b", "c"]), &mut cells, &grid);
    assert_eq!(places, [(1, 1), (0, 0), (2, 1), (1, 0)]);
    let (_, added) = arrange(&keys(&["a"]), &mut cells, &grid);
    assert!(!added);
}

#[test]
fn a_small_display_does_not_forget_the_places_of_a_large_one() {
    let mut cells = HashMap::from([("a".to_owned(), (9, 9))]);
    let (places, added) = arrange(&keys(&["a", "b", "c"]), &mut cells, &grid(2., 1.));
    assert_eq!(places[0], (0, 0));
    assert_eq!(cells["a"], (9, 9));
    assert!(added);
    // Too many icons share the last place and are not saved there.
    assert_eq!(places[2], (1, 0));
    assert!(!cells.contains_key("c"));
}

#[test]
fn a_dragged_icon_goes_to_the_closest_free_place() {
    let grid = grid(4., 4.);
    let used = HashSet::from([(2, 1)]);
    let right = vec2(CELL.x * 2., CELL.y);
    let moved = shift(&[("a".into(), (0, 0))], used, right, &grid);
    assert_ne!(moved[0].1, (2, 1));
    let away = (i32::from(moved[0].1.0) - 2).abs() + (i32::from(moved[0].1.1) - 1).abs();
    assert_eq!(away, 1);
    let far = shift(&[("a".into(), (0, 0))], HashSet::new(), right * 50., &grid);
    assert_eq!(far[0].1, (3, 3));
}

#[test]
fn arrow_keys_follow_the_direction() {
    let grid = grid(3., 3.);
    let places = [(0, 0), (1, 0), (0, 1), (2, 2)];
    let from = |cell| Some(grid.rect(cell).center());
    assert_eq!(nearest(None, vec2(1., 0.), &places, &grid), Some(0));
    assert_eq!(nearest(from((0, 0)), vec2(1., 0.), &places, &grid), Some(1));
    assert_eq!(nearest(from((0, 0)), vec2(0., 1.), &places, &grid), Some(2));
    assert_eq!(nearest(from((0, 0)), vec2(0., -1.), &places, &grid), None);
}

#[test]
fn ordered_icons_go_around_widgets() {
    let mut grid = grid(2., 2.);
    grid.taken = vec![grid.rect((0, 1))];
    assert_eq!(grid.in_order(4), [(0, 0), (1, 0), (1, 1), (1, 1)]);
}
