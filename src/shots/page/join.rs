//! Finds how far a page went between two pictures, and joins them. Only
//! calculations.

use super::Picture;

/// Every row is told from the others by the brightness of so many parts.
const PARTS: usize = 48;
/// Scroll bars at the right edge move the other way.
const SEEN: usize = 90;
/// Two parts that differ by less look the same.
const NEAR: u8 = 2;
/// So many rows with something in them have to agree.
const PROOF: usize = 8;
/// A larger picture is more than graphics cards can show at once.
pub const LONGEST: usize = 16_000;

type Row = [u8; PARTS];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// It went on by so many rows.
    Joined(usize),
    /// Nothing moved, so this is the end of the page.
    Same,
    /// The two pictures have nothing in common.
    Lost,
    /// The joined picture is as long as it may be.
    Full,
}

pub struct Joiner {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
    last: Picture,
    rows: Vec<Row>,
    /// Where the part starts that stays at the bottom of the window.
    foot: Option<usize>,
    /// Rows for one click of the wheel.
    click: Option<f32>,
    /// The clicks before the next picture.
    clicks: u32,
}

fn rows(picture: &Picture) -> Vec<Row> {
    let [width, _] = picture.size;
    let seen = (width * SEEN / 100).max(1);
    let bright = |pixel: &[u8]| {
        (u32::from(pixel[0]) * 2 + u32::from(pixel[1]) * 5 + u32::from(pixel[2])) / 8
    };
    let row = |line: &[u8]| {
        std::array::from_fn(|part| {
            let (start, end) = (part * seen / PARTS, (part + 1) * seen / PARTS);
            let end = end.clamp(start + 1, width.max(start + 1));
            let Some(pixels) = line.get(start * 4..end * 4) else {
                return 0;
            };
            let sum: u32 = pixels.as_chunks::<4>().0.iter().map(|p| bright(p)).sum();
            (sum / (end - start) as u32) as u8
        })
    };
    picture.pixels.chunks_exact(width * 4).map(row).collect()
}

fn alike(a: &Row, b: &Row) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= NEAR)
}

/// How two pictures of the same page belong together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Seam {
    by: usize,
    /// So many rows at the top stay where they are.
    head: usize,
    /// What is below this row stays where it is.
    foot: usize,
}

/// `None` when nothing fits, and a seam of 0 when nothing moved. `expected` is
/// how far it should have gone, which tells apart the rows of an even list.
fn seam(old: &[Row], new: &[Row], expected: Option<usize>) -> Option<Seam> {
    let same = |rows: &mut dyn Iterator<Item = (&Row, &Row)>| {
        rows.take_while(|(old, new)| alike(old, new)).count()
    };
    let top = same(&mut old.iter().zip(new));
    if top == old.len() {
        return Some(Seam {
            by: 0,
            head: top,
            foot: top,
        });
    }
    let foot = old.len() - same(&mut old.iter().zip(new).rev());
    let telling: Vec<bool> = (0..old.len())
        .map(|at| at > 0 && !alike(&old[at], &old[at - 1]))
        .collect();
    let least = ((foot - top) / 8).max(24);
    let mut best: Option<(usize, usize, Seam)> = None;
    for by in 1..(foot - top).saturating_sub(least) {
        let overlap = foot - top - by;
        let (mut wrong, mut proof, mut last_right) = (0, 0, None);
        for step in 0..overlap {
            let at = top + step;
            if alike(&old[at + by], &new[at]) {
                proof += usize::from(telling[at + by]);
                last_right = Some(at);
            } else {
                wrong += 1;
                if wrong * 5 > overlap {
                    break;
                }
            }
        }
        // What is wrong at the end belongs to a part that stays and changes,
        // such as a line that says how far one has scrolled.
        let Some(last_right) = last_right.filter(|_| wrong * 5 <= overlap) else {
            continue;
        };
        let tail = top + overlap - 1 - last_right;
        if proof < PROOF || (wrong - tail) * 12 > overlap {
            continue;
        }
        let far = expected.map_or(by, |expected| expected.abs_diff(by));
        let place = (far, wrong);
        let seam = Seam {
            by,
            head: top,
            foot: foot - tail,
        };
        let known = best.map(|(far, wrong, _)| (far, wrong));
        // Without knowing better, the one with the fewest faults is right.
        let better = match (known, expected) {
            (None, _) => true,
            (Some(known), Some(_)) => place < known,
            (Some((_, known)), None) => wrong < known,
        };
        if better {
            best = Some((far, wrong, seam));
        }
    }
    best.map(|(_, _, seam)| seam)
}

impl Joiner {
    pub fn new(first: Picture) -> Self {
        let [width, height] = first.size;
        Self {
            width,
            height,
            pixels: Vec::new(),
            rows: rows(&first),
            last: first,
            foot: None,
            click: None,
            clicks: 1,
        }
    }

    fn cut(&self, from: usize, to: usize) -> &[u8] {
        &self.last.pixels[from * self.width * 4..to * self.width * 4]
    }

    pub fn add(&mut self, next: &Picture) -> Step {
        if next.size != self.last.size {
            return Step::Lost;
        }
        let new = rows(next);
        let clicks = self.clicks as f32;
        let expected = self.click.map(|click| (click * clicks).round() as usize);
        let Some(found) = seam(&self.rows, &new, expected) else {
            return Step::Lost;
        };
        if found.by == 0 {
            return Step::Same;
        }
        let foot = match self.foot {
            Some(foot) => foot,
            None => {
                self.pixels = self.cut(0, found.foot).to_vec();
                self.foot = Some(found.foot);
                found.foot
            }
        };
        if found.head + found.by >= foot {
            return Step::Lost;
        }
        self.last = next.clone();
        self.rows = new;
        // Some apps draw a line or a shade at the edges of what scrolls. So the
        // seam is in the middle of what both pictures show, away from them.
        let again = (foot - found.head - found.by) / 2;
        let new = self.cut(foot - found.by - again, foot).to_vec();
        let kept = self.pixels.len() - again * self.width * 4;
        self.pixels.truncate(kept);
        self.pixels.extend_from_slice(&new);
        if self.pixels.len() / (self.width * 4) + self.height - foot >= LONGEST {
            return Step::Full;
        }
        Step::Joined(found.by)
    }

    /// How many clicks of the wheel come next: nearly half of what is seen, so
    /// that enough is left to compare.
    pub fn clicks(&mut self, rows: usize) -> u32 {
        let one = rows as f32 / self.clicks as f32;
        // The last step of a page is shorter.
        let one = self.click.map_or(one, |known| known.max(one));
        self.click = Some(one);
        let next = self.height as f32 * 0.4 / one.max(1.);
        self.clicks = (next as u32).clamp(1, 15);
        self.clicks
    }

    pub fn finish(mut self) -> Picture {
        let Some(foot) = self.foot else {
            return self.last;
        };
        let rest = self.cut(foot, self.height).to_vec();
        self.pixels.extend_from_slice(&rest);
        let height = self.pixels.len() / (self.width * 4);
        Picture {
            size: [self.width, height],
            pixels: self.pixels,
        }
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
