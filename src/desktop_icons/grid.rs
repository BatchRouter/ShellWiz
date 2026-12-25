//! The places icons can be in.

use super::*;

pub(super) struct Grid {
    corner: Pos2,
    columns: u16,
    rows: u16,
    cell: Vec2,
    pub(super) taken: Vec<Rect>,
}

impl Grid {
    pub(super) fn new(area: Rect, taken: &[Rect], cell: Vec2) -> Self {
        let room = area.shrink(MARGIN);
        let count = |length: f32, cell: f32| (length / cell).floor().clamp(1., 500.) as u16;
        Self {
            corner: room.min,
            columns: count(room.width(), cell.x),
            rows: count(room.height(), cell.y),
            cell,
            taken: taken.to_vec(),
        }
    }

    pub(super) fn rect(&self, cell: Cell) -> Rect {
        let offset = vec2(
            f32::from(cell.0) * self.cell.x,
            f32::from(cell.1) * self.cell.y,
        );
        Rect::from_min_size(self.corner + offset, self.cell)
    }

    fn free(&self, cell: Cell) -> bool {
        let rect = self.rect(cell).shrink(4.);
        cell.0 < self.columns
            && cell.1 < self.rows
            && !self.taken.iter().any(|taken| taken.intersects(rect))
    }

    /// The first free places, for icons the desktop orders itself. Those that
    /// do not fit share the last one.
    pub(super) fn in_order(&self, count: usize) -> Vec<Cell> {
        let last = (self.columns - 1, self.rows - 1);
        let mut places: Vec<_> = self.cells().take(count).collect();
        places.resize(count, last);
        places
    }

    /// Top to bottom, then the next column.
    fn cells(&self) -> impl Iterator<Item = Cell> + '_ {
        (0..self.columns)
            .flat_map(|column| (0..self.rows).map(move |row| (column, row)))
            .filter(|cell| self.free(*cell))
    }
}

/// A place for every icon, and whether a new one was given out. A place that
/// does not fit on this display is kept for later.
pub(super) fn arrange(
    keys: &[String],
    cells: &mut HashMap<String, Cell>,
    grid: &Grid,
) -> (Vec<Cell>, bool) {
    let mut used = HashSet::new();
    let mut places: Vec<Option<Cell>> = keys
        .iter()
        .map(|key| {
            let cell = *cells.get(key)?;
            (grid.free(cell) && used.insert(cell)).then_some(cell)
        })
        .collect();
    let mut added = false;
    let mut open = grid.cells();
    for (key, place) in keys.iter().zip(&mut places) {
        if place.is_some() {
            continue;
        }
        let Some(cell) = open.find(|cell| !used.contains(cell)) else {
            break;
        };
        used.insert(cell);
        *place = Some(cell);
        if !cells.contains_key(key) {
            cells.insert(key.clone(), cell);
            added = true;
        }
    }
    let last = (grid.columns - 1, grid.rows - 1);
    let places = places.into_iter().map(|cell| cell.unwrap_or(last));
    (places.collect(), added)
}

/// New places after a drag. Something in the way moves the icon to the closest
/// free place.
pub(super) fn shift(
    moved: &[(String, Cell)],
    mut used: HashSet<Cell>,
    offset: Vec2,
    grid: &Grid,
) -> Vec<(String, Cell)> {
    let mut result = Vec::new();
    for (key, from) in moved {
        let wanted = grid.rect(*from).center() + offset;
        let closest = grid
            .cells()
            .filter(|cell| !used.contains(cell))
            .min_by(|a, b| {
                let distance = |cell: &Cell| grid.rect(*cell).center().distance_sq(wanted);
                distance(a).total_cmp(&distance(b))
            });
        if let Some(cell) = closest {
            used.insert(cell);
            result.push((key.clone(), cell));
        }
    }
    result
}

/// The next icon in the direction of an arrow key.
pub(super) fn nearest(
    from: Option<Pos2>,
    step: Vec2,
    places: &[Cell],
    grid: &Grid,
) -> Option<usize> {
    let Some(from) = from else {
        return (!places.is_empty()).then_some(0);
    };
    let distance = |place: &Cell| {
        let way = grid.rect(*place).center() - from;
        let ahead = way.dot(step);
        let aside = (way - step * ahead).length();
        (ahead > 1.).then_some(ahead + aside * 3.)
    };
    places
        .iter()
        .enumerate()
        .filter_map(|(index, place)| Some((index, distance(place)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}
