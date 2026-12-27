//! The mouse pointer, drawn by code for any size. A shape is made of a few
//! simple parts, and an edge in the other color goes around all of them, so it
//! can be seen on any background.
pub mod files;

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

/// Everything is drawn on a field of 32 by 32, of which a pointer of size 24
/// makes one pixel each.
const FIELD: f32 = 32.;
const EDGE: f32 = 1.4;
/// Pictures of one turn of the ring that says "wait".
pub const STEPS: u32 = 24;
/// Milliseconds each of them stays.
pub const PACE: u32 = 40;

type Spot = [f32; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Arrow,
    Menu,
    Help,
    Copy,
    Link,
    Busy,
    Wait,
    Finger,
    Open,
    Closed,
    Text,
    TextAcross,
    Cross,
    Cell,
    All,
    Never,
    ZoomIn,
    ZoomOut,
    Columns,
    Rows,
    /// Two arrow heads, turned by so many eighths of a circle.
    Both(u8),
}

/// Each form with the names that programs ask for it by. The first is the one
/// of the web and of Wayland, the others are those of X11, GTK and Qt.
pub const FORMS: &[(Form, &[&str])] = &[
    (
        Form::Arrow,
        &["default", "left_ptr", "arrow", "top_left_arrow"],
    ),
    (Form::Menu, &["context-menu"]),
    (
        Form::Help,
        &["help", "question_arrow", "whats_this", "left_ptr_help"],
    ),
    (Form::Copy, &["copy", "dnd-copy"]),
    (Form::Link, &["alias", "dnd-link", "link"]),
    (Form::Busy, &["progress", "left_ptr_watch", "half-busy"]),
    (Form::Wait, &["wait", "watch"]),
    (Form::Finger, &["pointer", "hand2", "pointing_hand", "hand"]),
    (Form::Open, &["grab", "openhand", "hand1"]),
    (
        Form::Closed,
        &["grabbing", "closedhand", "dnd-none", "dnd-move"],
    ),
    (Form::Text, &["text", "xterm", "ibeam"]),
    (Form::TextAcross, &["vertical-text"]),
    (
        Form::Cross,
        &[
            "crosshair",
            "cross",
            "tcross",
            "cross_reverse",
            "diamond_cross",
        ],
    ),
    (Form::Cell, &["cell", "plus"]),
    (Form::All, &["all-scroll", "move", "fleur", "size_all"]),
    (
        Form::Never,
        &[
            "not-allowed",
            "no-drop",
            "forbidden",
            "crossed_circle",
            "circle",
        ],
    ),
    (Form::ZoomIn, &["zoom-in"]),
    (Form::ZoomOut, &["zoom-out"]),
    (Form::Columns, &["col-resize", "split_h"]),
    (Form::Rows, &["row-resize", "split_v"]),
    (
        Form::Both(0),
        &[
            "ew-resize",
            "e-resize",
            "w-resize",
            "sb_h_double_arrow",
            "left_side",
            "right_side",
            "size_hor",
            "h_double_arrow",
        ],
    ),
    (
        Form::Both(1),
        &[
            "nwse-resize",
            "nw-resize",
            "se-resize",
            "top_left_corner",
            "bottom_right_corner",
            "bd_double_arrow",
            "size_fdiag",
        ],
    ),
    (
        Form::Both(2),
        &[
            "ns-resize",
            "n-resize",
            "s-resize",
            "sb_v_double_arrow",
            "top_side",
            "bottom_side",
            "size_ver",
            "v_double_arrow",
        ],
    ),
    (
        Form::Both(3),
        &[
            "nesw-resize",
            "ne-resize",
            "sw-resize",
            "top_right_corner",
            "bottom_left_corner",
            "fd_double_arrow",
            "size_bdiag",
        ],
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub body: [u8; 3],
    pub edge: [u8; 3],
    pub accent: [u8; 3],
}

const STOP: [u8; 3] = [0xe5, 0x48, 0x4d];

#[derive(Clone, Copy)]
enum Ink {
    Body,
    Edge,
    Accent,
    Stop,
}

enum Outline {
    /// Corners, rounded by so much.
    Corners(Vec<Spot>, f32),
    /// From, to, and half its width.
    Line(Spot, Spot, f32),
    /// Middle, radius, half its width, where it starts and how far it goes.
    Ring(Spot, f32, f32, f32, f32),
}

struct Part {
    outline: Outline,
    ink: Ink,
    /// Whether the edge goes around it. Lines inside a shape have none.
    edged: bool,
}

/// One picture, four bytes for each pixel, the colors already multiplied with
/// how much covers what is below.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawing {
    pub side: u32,
    /// The pixel that clicks.
    pub hot: [u32; 2],
    pub rgba: Vec<u8>,
}

impl Form {
    /// Whether it moves.
    pub fn moves(self) -> bool {
        matches!(self, Self::Busy | Self::Wait)
    }

    /// Where it clicks, on the field.
    fn hot(self) -> Spot {
        match self {
            Self::Arrow | Self::Menu | Self::Help | Self::Copy | Self::Link | Self::Busy => {
                [6., 4.]
            }
            Self::Finger => [13., 4.],
            Self::ZoomIn | Self::ZoomOut => [14., 14.],
            _ => [16., 16.],
        }
    }

    fn parts(self, turn: f32) -> Vec<Part> {
        match self {
            Self::Arrow => vec![arrow()],
            Self::Menu => {
                let mut all = vec![
                    arrow(),
                    solid(
                        Outline::Corners(corners([17.5, 16.], [26.5, 27.]), 1.),
                        Ink::Body,
                    ),
                ];
                for y in [18.6, 21.5, 24.4] {
                    all.push(inner(Outline::Line([19.2, y], [24.8, y], 0.5), Ink::Edge));
                }
                all
            }
            Self::Help => vec![
                arrow(),
                badge(),
                inner(
                    Outline::Ring([22.5, 20.6], 2., 0.75, -PI, 1.25 * PI),
                    Ink::Edge,
                ),
                inner(Outline::Line([22.5, 23.], [22.5, 23.7], 0.75), Ink::Edge),
                inner(Outline::Line([22.5, 26.2], [22.5, 26.2], 0.95), Ink::Edge),
            ],
            Self::Copy => vec![
                arrow(),
                badge(),
                inner(Outline::Line([19.5, 22.5], [25.5, 22.5], 0.8), Ink::Edge),
                inner(Outline::Line([22.5, 19.5], [22.5, 25.5], 0.8), Ink::Edge),
            ],
            Self::Link => vec![
                arrow(),
                badge(),
                inner(Outline::Line([20., 25.], [25., 20.], 0.8), Ink::Edge),
                inner(Outline::Line([21.4, 20.], [25., 20.], 0.8), Ink::Edge),
                inner(Outline::Line([25., 20.], [25., 23.6], 0.8), Ink::Edge),
            ],
            Self::Busy => {
                let mut all = vec![arrow()];
                all.extend(ring([22.5, 22.5], 4.6, 1.3, turn));
                all
            }
            Self::Wait => ring([16., 16.], 8.6, 2., turn).into(),
            Self::Finger => hand([[4.5, 0.], [11.2, 0.4], [11.9, 0.9], [13.3, 1.7]], true),
            Self::Open => hand([[7.2, 0.6], [6., 0.], [6.8, 0.3], [9.2, 1.2]], true),
            Self::Closed => hand([[13., 0.5], [12.3, 0.], [12.5, 0.3], [13.4, 0.9]], false),
            Self::Text => beam(0.),
            Self::TextAcross => beam(FRAC_PI_2),
            Self::Cross => (0..4)
                .map(|side| {
                    let line = Outline::Line([19.5, 16.], [26., 16.], 0.6);
                    solid(turned(line, side as f32 * FRAC_PI_2), Ink::Body)
                })
                .chain([solid(
                    Outline::Line([16., 16.], [16., 16.], 0.7),
                    Ink::Accent,
                )])
                .collect(),
            Self::Cell => vec![
                solid(Outline::Line([9., 16.], [23., 16.], 1.7), Ink::Body),
                solid(Outline::Line([16., 9.], [16., 23.], 1.7), Ink::Body),
            ],
            Self::All => (0..4)
                .flat_map(|side| {
                    let angle = side as f32 * FRAC_PI_2;
                    [
                        solid(
                            turned(Outline::Line([16., 16.], [22., 16.], 1.1), angle),
                            Ink::Body,
                        ),
                        solid(turned(head(26.8, 3.6), angle), Ink::Body),
                    ]
                })
                .collect(),
            Self::Never => vec![
                solid(Outline::Ring([16., 16.], 8., 1.7, 0., TAU), Ink::Stop),
                solid(Outline::Line([10.4, 10.4], [21.6, 21.6], 1.6), Ink::Stop),
            ],
            Self::ZoomIn | Self::ZoomOut => {
                let mut all = vec![
                    solid(Outline::Line([19.6, 19.6], [25.8, 25.8], 1.9), Ink::Body),
                    solid(Outline::Line([14., 14.], [14., 14.], 7.2), Ink::Body),
                    inner(Outline::Line([14., 14.], [14., 14.], 5.4), Ink::Edge),
                    inner(Outline::Line([11., 14.], [17., 14.], 0.9), Ink::Body),
                ];
                if self == Self::ZoomIn {
                    let up = Outline::Line([14., 11.], [14., 17.], 0.9);
                    all.push(inner(up, Ink::Body));
                }
                all
            }
            Self::Columns => split(0.),
            Self::Rows => split(FRAC_PI_2),
            Self::Both(eighths) => {
                let angle = f32::from(eighths) * FRAC_PI_4;
                let mut all = vec![solid(
                    turned(Outline::Line([10., 16.], [22., 16.], 1.2), angle),
                    Ink::Body,
                )];
                for side in [0., PI] {
                    all.push(solid(turned(head(27.5, 4.6), angle + side), Ink::Body));
                }
                all
            }
        }
    }

    /// `size` is what programs call the size of a pointer. `step` is one of the
    /// pictures of a form that moves.
    pub fn draw(self, size: u32, colors: Colors, step: u32) -> Drawing {
        let side = (size * 4).div_ceil(3).max(1);
        let scale = side as f32 / FIELD;
        let parts = self.parts(step as f32 / STEPS as f32 * TAU);
        let color = |ink| match ink {
            Ink::Body => colors.body,
            Ink::Edge => colors.edge,
            Ink::Accent => colors.accent,
            Ink::Stop => STOP,
        };
        let mut rgba = Vec::with_capacity((side * side * 4) as usize);
        for y in 0..side {
            for x in 0..side {
                let at = [x, y].map(|n| (n as f32 + 0.5) / scale);
                let below = [at[0], at[1] - 1.];
                let around = |at| {
                    let edged = parts.iter().filter(|part| part.edged);
                    edged
                        .map(|part| part.outline.distance(at))
                        .fold(99., f32::min)
                        - EDGE
                };
                // A soft shadow lifts it off a background of the same color.
                let shade = 0.32 * (1. - (around(below) / 2.4).clamp(0., 1.)).powi(2);
                let mut pixel = [0., 0., 0., shade];
                let cover = |distance: f32| (0.5 - distance * scale).clamp(0., 1.);
                over(&mut pixel, colors.edge, cover(around(at)));
                for part in &parts {
                    over(
                        &mut pixel,
                        color(part.ink),
                        cover(part.outline.distance(at)),
                    );
                }
                rgba.extend(pixel.map(|value| (value * 255.).round() as u8));
            }
        }
        let last = side - 1;
        Drawing {
            side,
            hot: self.hot().map(|n| ((n * scale) as u32).min(last)),
            rgba,
        }
    }
}

fn over(pixel: &mut [f32; 4], [r, g, b]: [u8; 3], part: f32) {
    let new = [r, g, b, 255].map(|value| f32::from(value) / 255. * part);
    for (old, new) in pixel.iter_mut().zip(new) {
        *old = new + *old * (1. - part);
    }
}

fn solid(outline: Outline, ink: Ink) -> Part {
    Part {
        outline,
        ink,
        edged: true,
    }
}

fn inner(outline: Outline, ink: Ink) -> Part {
    Part {
        outline,
        ink,
        edged: false,
    }
}

fn arrow() -> Part {
    let corners = vec![[7.6, 6.], [7.6, 23.2], [12.2, 18.6], [18.9, 18.]];
    solid(Outline::Corners(corners, 0.9), Ink::Body)
}

fn badge() -> Part {
    solid(Outline::Line([22.5, 22.5], [22.5, 22.5], 5.4), Ink::Accent)
}

fn corners([left, top]: Spot, [right, bottom]: Spot) -> Vec<Spot> {
    vec![[left, top], [right, top], [right, bottom], [left, bottom]]
}

/// The ring that turns, and the way it takes.
fn ring(middle: Spot, radius: f32, half: f32, turn: f32) -> [Part; 2] {
    [
        solid(Outline::Ring(middle, radius, half, 0., TAU), Ink::Body),
        inner(
            Outline::Ring(middle, radius, half, turn - FRAC_PI_2, TAU * 0.3),
            Ink::Accent,
        ),
    ]
}

/// An arrow head to the right, with its tip at `tip` and so much up and down.
fn head(tip: f32, half: f32) -> Outline {
    let back = tip - half - 0.8;
    let corners = vec![
        [tip - 1., 16.],
        [back, 16. - half + 0.8],
        [back, 16. + half - 0.8],
    ];
    Outline::Corners(corners, 0.8)
}

/// Two heads that move away from a line between them.
fn split(angle: f32) -> Vec<Part> {
    let mut all: Vec<_> = [14.4, 17.6]
        .map(|x| {
            let line = Outline::Line([x, 8.], [x, 24.], 0.8);
            solid(turned(line, angle), Ink::Body)
        })
        .into();
    for side in [0., PI] {
        let line = Outline::Line([20., 16.], [23., 16.], 1.1);
        all.push(solid(turned(line, angle + side), Ink::Body));
        all.push(solid(turned(head(27.8, 3.8), angle + side), Ink::Body));
    }
    all
}

fn beam(angle: f32) -> Vec<Part> {
    let mut all = vec![solid(
        turned(Outline::Line([16., 8.6], [16., 23.4], 0.8), angle),
        Ink::Body,
    )];
    for (y, out) in [(8., -1.), (24., 1.)] {
        for x in [-3.2, 3.2] {
            let line = Outline::Line([16., y - out * 0.6], [16. + x, y + out * 0.6], 0.8);
            all.push(solid(turned(line, angle), Ink::Body));
        }
    }
    all
}

/// Four fingers, each with the height of its tip and how far it leans, and a
/// thumb that lies beside the hand or over it.
fn hand(tips: [Spot; 4], thumb: bool) -> Vec<Part> {
    const WIDE: f32 = 1.75;
    let finger = |at: usize| 13. + at as f32 * 3.6;
    let mut all = vec![
        solid(
            Outline::Corners(
                vec![
                    [13.2, 17.],
                    [22.2, 17.],
                    [21.8, 23.4],
                    [19.8, 26.],
                    [15.2, 26.],
                    [12.6, 22.4],
                ],
                2.2,
            ),
            Ink::Body,
        ),
        solid(
            if thumb {
                Outline::Line([8.7, 16.6], [13.4, 22.4], 1.8)
            } else {
                Outline::Line([11., 18.4], [13.6, 22.4], 1.8)
            },
            Ink::Body,
        ),
    ];
    for (at, [tip, _]) in tips.into_iter().enumerate() {
        let x = finger(at);
        all.push(solid(
            Outline::Line([x, tip + WIDE], [x.min(23.), 19.], WIDE),
            Ink::Body,
        ));
    }
    // The lines between the fingers.
    for at in 0..3 {
        let x = (finger(at) + finger(at + 1)) / 2.;
        let top = tips[at][0].max(tips[at + 1][0]) + WIDE;
        all.push(inner(Outline::Line([x, top], [x, 18.2], 0.4), Ink::Edge));
    }
    all
}

fn turned(outline: Outline, angle: f32) -> Outline {
    if angle == 0. {
        return outline;
    }
    let (sin, cos) = angle.sin_cos();
    let turn = |[x, y]: Spot| {
        let (x, y) = (x - 16., y - 16.);
        [16. + x * cos - y * sin, 16. + x * sin + y * cos]
    };
    match outline {
        Outline::Corners(spots, round) => {
            Outline::Corners(spots.into_iter().map(turn).collect(), round)
        }
        Outline::Line(from, to, half) => Outline::Line(turn(from), turn(to), half),
        Outline::Ring(middle, radius, half, from, sweep) => {
            Outline::Ring(turn(middle), radius, half, from + angle, sweep)
        }
    }
}

impl Outline {
    /// How far a spot is away. Below zero it lies inside.
    fn distance(&self, at: Spot) -> f32 {
        match self {
            Self::Corners(spots, round) => corners_distance(spots, at) - round,
            Self::Line(from, to, half) => line_distance(*from, *to, at) - half,
            Self::Ring(middle, radius, half, from, sweep) => {
                let [x, y] = [at[0] - middle[0], at[1] - middle[1]];
                let along = (y.atan2(x) - from).rem_euclid(TAU);
                if along <= *sweep {
                    return (x.hypot(y) - radius).abs() - half;
                }
                let end = |angle: f32| {
                    let spot = [radius * angle.cos(), radius * angle.sin()];
                    (x - spot[0]).hypot(y - spot[1])
                };
                end(*from).min(end(from + sweep)) - half
            }
        }
    }
}

fn line_distance([ax, ay]: Spot, [bx, by]: Spot, [x, y]: Spot) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let long = dx * dx + dy * dy;
    let part = if long == 0. {
        0.
    } else {
        (((x - ax) * dx + (y - ay) * dy) / long).clamp(0., 1.)
    };
    (x - ax - part * dx).hypot(y - ay - part * dy)
}

fn corners_distance(spots: &[Spot], [x, y]: Spot) -> f32 {
    let mut near = f32::MAX;
    let mut inside = false;
    for (at, a) in spots.iter().enumerate() {
        let b = spots[(at + 1) % spots.len()];
        near = near.min(line_distance(*a, b, [x, y]));
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
    }
    if inside { -near } else { near }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: Colors = Colors {
        body: [16, 22, 31],
        edge: [255, 255, 255],
        accent: [0x82, 0xc9, 0xff],
    };

    fn covered(drawing: &Drawing, x: u32, y: u32) -> u8 {
        drawing.rgba[((y * drawing.side + x) * 4 + 3) as usize]
    }

    #[test]
    fn every_form_fits_and_clicks_on_something_seen() {
        for &(form, names) in FORMS {
            assert!(!names.is_empty());
            for size in [16, 24, 32, 36, 48, 96] {
                let drawing = form.draw(size, DARK, 0);
                let side = drawing.side;
                assert_eq!(drawing.rgba.len(), (side * side * 4) as usize);
                let rim = (0..side).flat_map(|n| [(n, 0), (0, n), (n, side - 1), (side - 1, n)]);
                for (x, y) in rim {
                    assert!(
                        covered(&drawing, x, y) < 90,
                        "{form:?} at {size} is cut off"
                    );
                }
                let [x, y] = drawing.hot;
                let near = (x.saturating_sub(1)..=x + 1)
                    .flat_map(|x| (y.saturating_sub(1)..=y + 1).map(move |y| (x, y)))
                    .map(|(x, y)| covered(&drawing, x, y))
                    .max();
                // The middle of the ring is empty.
                assert!(near > Some(60) || form == Form::Wait, "{form:?} at {size}");
            }
        }
    }

    #[test]
    fn no_name_is_used_twice() {
        let names: Vec<_> = FORMS.iter().flat_map(|(_, names)| *names).collect();
        let once: std::collections::HashSet<_> = names.iter().collect();
        assert_eq!(once.len(), names.len());
    }

    #[test]
    fn only_the_ring_moves() {
        for &(form, _) in FORMS {
            let differ = form.draw(24, DARK, 0) != form.draw(24, DARK, STEPS / 2);
            assert_eq!(differ, form.moves(), "{form:?}");
        }
    }

    #[test]
    fn colors_never_exceed_what_covers() {
        let drawing = Form::Finger.draw(48, DARK, 0);
        for [r, g, b, a] in drawing.rgba.as_chunks::<4>().0 {
            assert!(r.max(g).max(b) <= a);
        }
    }
}
