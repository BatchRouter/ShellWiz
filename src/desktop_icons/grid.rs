//! The places icons can be in, on every display.

use super::*;

/// A display by its number, and a place on it.
pub(super) type Spot = (usize, Cell);

pub(super) struct Grid {
    /// The connector of the display.
    name: String,
    area: Rect,
    columns: u16,
    rows: u16,
    cell: Vec2,
    taken: Vec<Rect>,
}

impl Grid {
    fn rect(&self, cell: Cell) -> Rect {
        let offset = vec2(
            f32::from(cell.0) * self.cell.x,
            f32::from(cell.1) * self.cell.y,
        );
        Rect::from_min_size(self.area.shrink(MARGIN).min + offset, self.cell)
    }

    fn free(&self, cell: Cell) -> bool {
        let rect = self.rect(cell).shrink(4.);
        cell.0 < self.columns
            && cell.1 < self.rows
            && !self.taken.iter().any(|taken| taken.intersects(rect))
    }

    /// Top to bottom, then the next column.
    fn cells(&self) -> impl Iterator<Item = Cell> + '_ {
        (0..self.columns)
            .flat_map(|column| (0..self.rows).map(move |row| (column, row)))
            .filter(|cell| self.free(*cell))
    }
}

/// The grids of all displays. `taken` is what widgets use.
pub(super) struct Desk {
    grids: Vec<Grid>,
    main: usize,
}

impl Desk {
    pub(super) fn new(screens: &[Screen], taken: &[Rect], cell: Vec2) -> Self {
        let count = |length: f32, cell: f32| (length / cell).floor().clamp(1., 500.) as u16;
        let grids = screens.iter().map(|screen| {
            let room = screen.area.shrink(MARGIN);
            Grid {
                name: screen.name.clone(),
                area: screen.area,
                columns: count(room.width(), cell.x),
                rows: count(room.height(), cell.y),
                cell,
                taken: taken.to_vec(),
            }
        });
        Self {
            grids: grids.collect(),
            main: screens
                .iter()
                .position(|screen| screen.primary)
                .unwrap_or(0),
        }
    }

    pub(super) fn rect(&self, (screen, cell): Spot) -> Rect {
        self.grids[screen].rect(cell)
    }

    /// The display a place was saved for, when it is there.
    fn home(&self, display: &str) -> Option<usize> {
        if display.is_empty() {
            return Some(self.main);
        }
        self.grids.iter().position(|grid| grid.name == display)
    }

    fn spots(&self) -> impl Iterator<Item = Spot> + '_ {
        let grids = self.grids.iter().enumerate();
        grids.flat_map(|(index, grid)| grid.cells().map(move |cell| (index, cell)))
    }

    /// The free place closest to `wanted`, on the preferred display as long as
    /// that one has any.
    fn closest(&self, wanted: Pos2, preferred: usize, used: &HashSet<Spot>) -> Option<Spot> {
        let far = |spot: &Spot| self.rect(*spot).center().distance_sq(wanted);
        self.spots()
            .filter(|spot| !used.contains(spot))
            .min_by(|a, b| {
                (a.0 != preferred)
                    .cmp(&(b.0 != preferred))
                    .then(far(a).total_cmp(&far(b)))
            })
    }

    /// Where icons go that have no place, and those that no display has room
    /// for.
    fn last(&self) -> Spot {
        let grid = &self.grids[self.main];
        (self.main, (grid.columns - 1, grid.rows - 1))
    }

    /// The first free places of the main display, for icons the desktop orders
    /// itself. Those that do not fit share the last one.
    pub(super) fn in_order(&self, count: usize) -> Vec<Spot> {
        let cells = self.grids[self.main].cells();
        let mut places: Vec<_> = cells.take(count).map(|cell| (self.main, cell)).collect();
        places.resize(count, self.last());
        places
    }
}

/// Which place every icon gets on these displays, and whether a new one was
/// saved. An icon whose display is gone, or whose place no longer fits, is shown
/// on the closest free place, and what was saved stays for later.
pub(super) fn arrange(
    keys: &[String],
    saved: &mut HashMap<String, Saved>,
    desk: &Desk,
) -> (Vec<Spot>, bool) {
    let mut used = HashSet::new();
    let mut places: Vec<Option<Spot>> = keys
        .iter()
        .map(|key| {
            let saved = saved.get(key)?;
            let spot = (desk.home(&saved.display)?, saved.cell);
            (desk.grids[spot.0].free(spot.1) && used.insert(spot)).then_some(spot)
        })
        .collect();
    // Those with a place come before new ones.
    for (key, place) in keys.iter().zip(&mut places) {
        let Some(saved) = saved.get(key).filter(|_| place.is_none()) else {
            continue;
        };
        let screen = desk.home(&saved.display).unwrap_or(desk.main);
        let wanted = desk.rect((screen, saved.cell)).center();
        *place = desk.closest(wanted, screen, &used);
        used.extend(*place);
    }
    let mut added = false;
    for (key, place) in keys.iter().zip(&mut places) {
        if place.is_some() {
            continue;
        }
        let main = desk.grids[desk.main].cells().map(|cell| (desk.main, cell));
        let Some(spot) = main.chain(desk.spots()).find(|spot| !used.contains(spot)) else {
            break;
        };
        used.insert(spot);
        *place = Some(spot);
        if !saved.contains_key(key) {
            saved.insert(key.clone(), desk.saved(spot));
            added = true;
        }
    }
    let places = places.into_iter().map(|spot| spot.unwrap_or(desk.last()));
    (places.collect(), added)
}

impl Desk {
    fn saved(&self, (screen, cell): Spot) -> Saved {
        Saved {
            display: self.grids[screen].name.clone(),
            cell,
        }
    }

    /// Puts the icons of every display in order on it. Those whose display is
    /// gone keep what they had.
    pub(super) fn tidy(
        &self,
        keys: &[String],
        places: &[Spot],
        saved: &mut HashMap<String, Saved>,
    ) {
        let mut open: Vec<_> = self.grids.iter().map(Grid::cells).collect();
        for (key, &(screen, _)) in keys.iter().zip(places) {
            let away = saved
                .get(key)
                .is_some_and(|saved| self.home(&saved.display).is_none());
            if let Some(cell) = (!away).then(|| open[screen].next()).flatten() {
                saved.insert(key.clone(), self.saved((screen, cell)));
            }
        }
    }
}

/// New places after a drag, also on another display. Something in the way moves
/// the icon to the closest free place. What did not move is not returned.
pub(super) fn shift(
    moved: &[(String, Spot)],
    mut used: HashSet<Spot>,
    offset: Vec2,
    desk: &Desk,
) -> Vec<(String, Saved)> {
    let mut result = Vec::new();
    for (key, from) in moved {
        let wanted = desk.rect(*from).center() + offset;
        let under = desk
            .grids
            .iter()
            .position(|grid| grid.area.contains(wanted));
        if let Some(spot) = desk.closest(wanted, under.unwrap_or(from.0), &used) {
            used.insert(spot);
            if spot != *from {
                result.push((key.clone(), desk.saved(spot)));
            }
        }
    }
    result
}

/// The next icon in the direction of an arrow key.
pub(super) fn nearest(
    from: Option<Pos2>,
    step: Vec2,
    places: &[Spot],
    desk: &Desk,
) -> Option<usize> {
    let Some(from) = from else {
        return (!places.is_empty()).then_some(0);
    };
    let distance = |place: &Spot| {
        let way = desk.rect(*place).center() - from;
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
