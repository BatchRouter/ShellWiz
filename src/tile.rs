//! Puts all open windows beside each other, and back to where they were.
use crate::{
    layouts::Bounds,
    snap::{Place, Snap},
};

/// Where each window was before.
pub struct Tiled(Vec<(isize, u32, Place)>);

impl Tiled {
    /// Tiles these windows, each on the display that it is on.
    pub fn all(snap: &Snap, windows: &[(isize, u32)]) -> Result<Self, String> {
        let mut screens: Vec<(Bounds, Vec<(isize, u32)>)> = Vec::new();
        for &(id, pid) in windows {
            let Some(area) = snap.free_around(id, pid) else {
                continue;
            };
            match screens.iter_mut().find(|(other, _)| *other == area) {
                Some((_, there)) => there.push((id, pid)),
                None => screens.push((area, vec![(id, pid)])),
            }
        }
        let mut before = Vec::new();
        let mut failed = 0;
        for (area, there) in screens {
            for ((id, pid), tile) in there.iter().zip(grid(there.len(), area)) {
                let place = snap.place_of(*id, *pid);
                match place.filter(|_| snap.fill(*id, *pid, tile).is_ok()) {
                    Some(place) => before.push((*id, *pid, place)),
                    None => failed += 1,
                }
            }
        }
        if before.is_empty() {
            return Err(if failed == 0 {
                "There are no open windows to arrange.".into()
            } else {
                "The open windows could not be arranged.".into()
            });
        }
        Ok(Self(before))
    }

    /// Windows that are closed by now are left out.
    pub fn undo(self, snap: &Snap) {
        for (id, pid, place) in self.0 {
            let _ = snap.put_back(id, pid, place);
        }
    }
}

/// So many places that fill the area. The columns are as even as possible,
/// and those on the right have one more when it does not come out even.
fn grid(count: usize, [left, top, right, bottom]: Bounds) -> Vec<Bounds> {
    let mut columns = 1;
    while columns * columns < count {
        columns += 1;
    }
    let part = |from: i32, to: i32, index: usize, of: usize| {
        from + (i64::from(to - from) * index as i64 / of.max(1) as i64) as i32
    };
    let (each, more) = (count / columns, count % columns);
    let mut tiles = Vec::with_capacity(count);
    for column in 0..columns {
        let rows = each + usize::from(column >= columns - more);
        for row in 0..rows {
            tiles.push([
                part(left, right, column, columns),
                part(top, bottom, row, rows),
                part(left, right, column + 1, columns),
                part(top, bottom, row + 1, rows),
            ]);
        }
    }
    tiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_windows_are_one_and_two() {
        let tiles = grid(3, [0, 0, 1000, 600]);
        let wanted = [[0, 0, 500, 600], [500, 0, 1000, 300], [500, 300, 1000, 600]];
        assert_eq!(tiles, wanted);
        assert!(grid(0, [0, 0, 1000, 600]).is_empty());
    }

    #[test]
    fn the_tiles_fill_the_screen_without_overlap() {
        let area = [-1920, 40, 0, 1081];
        for count in 1..=30 {
            let tiles = grid(count, area);
            assert_eq!(tiles.len(), count);
            let size = |[a, b, c, d]: Bounds| i64::from(c - a) * i64::from(d - b);
            assert_eq!(tiles.iter().copied().map(size).sum::<i64>(), size(area));
            for (index, one) in tiles.iter().enumerate() {
                assert!(one[0] >= area[0] && one[2] <= area[2] && one[1] >= area[1]);
                for other in &tiles[index + 1..] {
                    let apart = one[2] <= other[0]
                        || other[2] <= one[0]
                        || one[3] <= other[1]
                        || other[3] <= one[1];
                    assert!(apart, "{count}: {one:?} {other:?}");
                }
            }
        }
    }
}
