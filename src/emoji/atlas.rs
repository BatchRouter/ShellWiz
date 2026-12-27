//! Which picture is where in the one texture. When it is full, the one that
//! was not looked at for longest makes room.

use std::collections::HashMap;

/// The side of the texture in pixels.
pub const SIDE: usize = 1024;

pub struct Atlas {
    pub cell: usize,
    /// The slot of a sign and the frame it was last drawn in.
    taken: HashMap<&'static str, (usize, u64)>,
    frame: u64,
}

impl Atlas {
    pub fn new(cell: usize) -> Self {
        Self {
            cell,
            taken: HashMap::new(),
            frame: 0,
        }
    }

    fn room(&self) -> usize {
        (SIDE / self.cell) * (SIDE / self.cell)
    }

    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    /// The corner of a slot.
    pub fn corner(&self, slot: usize) -> [usize; 2] {
        let across = SIDE / self.cell;
        [slot % across * self.cell, slot / across * self.cell]
    }

    /// Where this sign is, which also keeps it there.
    pub fn find(&mut self, sign: &str) -> Option<usize> {
        let (slot, seen) = self.taken.get_mut(sign)?;
        *seen = self.frame;
        Some(*slot)
    }

    /// A place for a new one. None when all are on the screen.
    pub fn place(&mut self, sign: &'static str) -> Option<usize> {
        if let Some(slot) = self.find(sign) {
            return Some(slot);
        }
        let slot = if self.taken.len() < self.room() {
            self.taken.len()
        } else {
            let oldest = self.taken.iter().min_by_key(|(_, (_, seen))| *seen);
            let (&sign, &(slot, seen)) = oldest?;
            if seen == self.frame {
                return None;
            }
            self.taken.remove(sign);
            slot
        };
        self.taken.insert(sign, (slot, self.frame));
        Some(slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_atlas_gives_up_the_oldest_and_keeps_what_is_seen() {
        // Four slots.
        let mut atlas = Atlas::new(SIDE / 2);
        for sign in ["a", "b", "c", "d"] {
            atlas.place(sign).unwrap();
        }
        assert_eq!(atlas.place("e"), None, "all are on the screen");
        assert_eq!(atlas.corner(3), [SIDE / 2, SIDE / 2]);
        atlas.next_frame();
        for sign in ["b", "c", "d"] {
            atlas.find(sign).unwrap();
        }
        assert_eq!(atlas.place("e"), Some(0));
        assert_eq!(atlas.find("a"), None);
        assert_eq!(atlas.place("f"), None);
    }
}
