//! What is drawn on a picture. The same pixels are shown and saved.

use super::{
    choose::{Area, dragged, within},
    picture::Picture,
};

pub const RED: [u8; 3] = [232, 52, 46];
const COVER: [u8; 3] = [16, 16, 18];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Pen,
    Box,
    Arrow,
    Text,
    Blur,
    Cover,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mark {
    Pen(Vec<[i32; 2]>),
    Box([i32; 2], [i32; 2]),
    Arrow([i32; 2], [i32; 2]),
    Blur(Area),
    Cover(Area),
    /// Letters that were already made into dots.
    Text {
        at: [i32; 2],
        width: usize,
        cover: Vec<u8>,
    },
}

impl Mark {
    /// What a drag with a tool makes. A click alone makes nothing but a dot
    /// of the pen.
    pub fn of(tool: Tool, path: &[[i32; 2]]) -> Option<Self> {
        let (from, to) = (*path.first()?, *path.last()?);
        let area = dragged(from, to);
        let wide = area[2] - area[0] > 2 || area[3] - area[1] > 2;
        match tool {
            Tool::Pen => Some(Self::Pen(path.to_vec())),
            Tool::Box => wide.then_some(Self::Box(from, to)),
            Tool::Arrow => wide.then_some(Self::Arrow(from, to)),
            Tool::Blur => wide.then_some(Self::Blur(area)),
            Tool::Cover => wide.then_some(Self::Cover(area)),
            Tool::Text => None,
        }
    }

    /// Draws it into the picture.
    pub fn draw(&self, picture: &mut Picture) {
        let thick = thickness(picture.size);
        match self {
            Self::Pen(path) => {
                dot(picture, path[0], thick);
                for pair in path.windows(2) {
                    line(picture, pair[0], pair[1], thick);
                }
            }
            Self::Box(from, to) => {
                let [left, top, right, bottom] = dragged(*from, *to);
                let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
                for side in 0..4 {
                    line(picture, corners[side], corners[(side + 1) % 4], thick);
                }
            }
            Self::Arrow(from, to) => {
                line(picture, *from, *to, thick);
                for wing in wings(*from, *to, thick) {
                    line(picture, *to, wing, thick);
                }
            }
            Self::Blur(area) => blur(picture, *area),
            Self::Cover(area) => {
                for [x, y] in places(picture, *area) {
                    picture.mix(x, y, COVER, 255);
                }
            }
            Self::Text { at, width, cover } => {
                for (number, &cover) in cover.iter().enumerate() {
                    let (x, y) = (number % width, number / width);
                    picture.mix(at[0] + x as i32, at[1] + y as i32, RED, cover);
                }
            }
        }
    }
}

/// Lines are thicker on a large picture, so they can still be seen.
pub fn thickness(size: [usize; 2]) -> i32 {
    (size[0].max(size[1]) as i32 / 320).clamp(3, 12)
}

/// The ends of the two short lines of an arrow.
fn wings(from: [i32; 2], to: [i32; 2], thick: i32) -> [[i32; 2]; 2] {
    let way = [(to[0] - from[0]) as f32, (to[1] - from[1]) as f32];
    let back = way[1].atan2(way[0]) + std::f32::consts::PI;
    let long = thick as f32 * 5.0;
    [-0.5_f32, 0.5].map(|turn| {
        let angle = back + turn;
        [
            to[0] + (angle.cos() * long).round() as i32,
            to[1] + (angle.sin() * long).round() as i32,
        ]
    })
}

fn places(picture: &Picture, area: Area) -> impl Iterator<Item = [i32; 2]> + use<> {
    let [left, top, right, bottom] = within(area, picture.whole()).unwrap_or_default();
    (top..bottom).flat_map(move |y| (left..right).map(move |x| [x, y]))
}

fn dot(picture: &mut Picture, [x, y]: [i32; 2], thick: i32) {
    let half = thick as f32 / 2.0;
    let reach = half.ceil() as i32;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            if ((dx * dx + dy * dy) as f32).sqrt() <= half {
                picture.mix(x + dx, y + dy, RED, 255);
            }
        }
    }
}

fn line(picture: &mut Picture, from: [i32; 2], to: [i32; 2], thick: i32) {
    let way = [to[0] - from[0], to[1] - from[1]];
    let steps = way[0].abs().max(way[1].abs()).max(1);
    for step in 0..=steps {
        let at = [0, 1].map(|side| from[side] + way[side] * step / steps);
        dot(picture, at, thick);
    }
}

/// Large squares of one color each, which nobody can read.
fn blur(picture: &mut Picture, area: Area) {
    let Some([left, top, right, bottom]) = within(area, picture.whole()) else {
        return;
    };
    let side = (thickness(picture.size) * 4).max(16);
    for y in (top..bottom).step_by(side as usize) {
        for x in (left..right).step_by(side as usize) {
            let square = [x, y, (x + side).min(right), (y + side).min(bottom)];
            let mut sum = [0u64; 3];
            let mut count = 0;
            for [x, y] in places(picture, square) {
                let pixel = picture.at(x, y).unwrap_or_default();
                for (sum, value) in sum.iter_mut().zip(pixel) {
                    *sum += u64::from(value);
                }
                count += 1;
            }
            let color = sum.map(|sum| (sum / count.max(1)) as u8);
            for [x, y] in places(picture, square) {
                picture.mix(x, y, color, 255);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stripes() -> Picture {
        let pixel = |n: usize| if n.is_multiple_of(2) { 0 } else { 200 };
        let pixels = (0..64 * 64).flat_map(|n| [pixel(n), pixel(n), pixel(n), 255]);
        Picture::new([64, 64], pixels.collect()).unwrap()
    }

    fn drawn(mark: Mark) -> Picture {
        let mut picture = stripes();
        mark.draw(&mut picture);
        picture
    }

    #[test]
    fn a_click_makes_no_box() {
        let click = [[5, 5], [6, 6]];
        for tool in [Tool::Box, Tool::Arrow, Tool::Blur, Tool::Cover, Tool::Text] {
            assert_eq!(Mark::of(tool, &click), None);
        }
        assert!(Mark::of(Tool::Pen, &click).is_some());
        assert_eq!(Mark::of(Tool::Pen, &[]), None);
        let cover = Mark::of(Tool::Cover, &[[20, 9], [3, 4]]);
        assert_eq!(cover, Some(Mark::Cover([3, 4, 20, 9])));
    }

    #[test]
    fn covered_and_blurred_places_cannot_be_read() {
        let covered = drawn(Mark::Cover([0, 0, 32, 32]));
        assert_eq!(covered.at(1, 0), Some([16, 16, 18, 255]));
        assert_eq!(covered.at(33, 0), stripes().at(33, 0));
        let blurred = drawn(Mark::Blur([0, 0, 32, 32]));
        assert_eq!(blurred.at(0, 0), blurred.at(1, 0));
        assert_eq!(blurred.at(0, 0), Some([100, 100, 100, 255]));
        assert_eq!(blurred.at(40, 40), stripes().at(40, 40));
    }

    #[test]
    fn a_box_leaves_its_inside_alone() {
        let boxed = drawn(Mark::Box([10, 10], [50, 50]));
        assert_eq!(boxed.at(10, 30).map(|p| p[0]), Some(RED[0]));
        assert_eq!(boxed.at(30, 30), stripes().at(30, 30));
        let arrow = drawn(Mark::Arrow([5, 32], [50, 32]));
        assert_eq!(arrow.at(20, 32).map(|p| p[0]), Some(RED[0]));
        let [one, two] = wings([0, 0], [100, 0], 3);
        assert!(one[0] < 100 && two[0] < 100 && one[1] == -two[1]);
    }

    #[test]
    fn letters_are_stamped_in_red() {
        let text = Mark::Text {
            at: [2, 3],
            width: 2,
            cover: vec![255, 0],
        };
        let picture = drawn(text);
        assert_eq!(picture.at(2, 3), Some([RED[0], RED[1], RED[2], 255]));
        assert_eq!(picture.at(3, 3), stripes().at(3, 3));
    }
}
