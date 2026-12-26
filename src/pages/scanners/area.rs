//! The part of the glass that is scanned, and the paper sizes for it.
use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

/// Names, width and height in millimetres.
const SIZES: [(&str, f32, f32); 5] = [
    ("A4", 210., 297.),
    ("Letter", 215.9, 279.4),
    ("A5", 148., 210.),
    ("A6", 105., 148.),
    ("10 × 15 cm", 100., 150.),
];
pub const WHOLE: &str = "Whole area";
pub const OWN: &str = "Own frame";
/// A smaller frame than this is a click that slipped, as a share of a side.
const SMALLEST: f32 = 0.05;

/// The whole area, as shares of it.
pub fn whole() -> Rect {
    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.))
}

/// The paper sizes that fit on this device, with the part each one covers.
pub fn sizes(width: f32, height: f32) -> Vec<(&'static str, Rect)> {
    let fits = SIZES
        .iter()
        .filter(|(_, w, h)| *w <= width + 0.5 && *h <= height + 0.5)
        .map(|&(name, w, h)| {
            let size = pos2((w / width).min(1.), (h / height).min(1.));
            (name, Rect::from_min_max(Pos2::ZERO, size))
        });
    std::iter::once((WHOLE, whole())).chain(fits).collect()
}

pub fn name(sizes: &[(&'static str, Rect)], area: Rect) -> &'static str {
    let near = |a: Pos2, b: Pos2| a.distance(b) < 0.001;
    sizes
        .iter()
        .find(|(_, size)| near(size.min, area.min) && near(size.max, area.max))
        .map_or(OWN, |(name, _)| name)
}

/// Left, top, width and height in millimetres.
pub fn millimetres(area: Rect, width: f32, height: f32) -> [f32; 4] {
    [
        area.min.x * width,
        area.min.y * height,
        area.width() * width,
        area.height() * height,
    ]
}

/// What a drag on the frame changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drag {
    /// The corner across from the one that is held stays.
    Corner(Pos2),
    /// The whole frame, held this far from its top left.
    Move(Vec2),
    New(Pos2),
}

/// What a press at this point takes hold of. `reach` is how near a corner
/// counts, as shares of each side.
pub fn take(area: Rect, at: Pos2, reach: Vec2) -> Drag {
    let corners = [
        (area.left_top(), area.right_bottom()),
        (area.right_top(), area.left_bottom()),
        (area.left_bottom(), area.right_top()),
        (area.right_bottom(), area.left_top()),
    ];
    let held = corners.iter().find(|(corner, _)| {
        (corner.x - at.x).abs() <= reach.x && (corner.y - at.y).abs() <= reach.y
    });
    match held {
        Some(&(_, across)) => Drag::Corner(across),
        None if area.contains(at) && area != whole() => Drag::Move(at - area.min),
        None => Drag::New(at),
    }
}

/// The frame while the pointer is there. It never leaves the area and never
/// gets too small to see.
pub fn dragged(area: Rect, drag: Drag, to: Pos2) -> Rect {
    let to = to.clamp(Pos2::ZERO, pos2(1., 1.));
    match drag {
        Drag::Corner(from) | Drag::New(from) => {
            let from = from.clamp(Pos2::ZERO, pos2(1., 1.));
            let new = Rect::from_two_pos(from, to);
            if new.width() < SMALLEST || new.height() < SMALLEST {
                area
            } else {
                new
            }
        }
        Drag::Move(held) => {
            let most = pos2(1., 1.) - area.size();
            let min = (to - held).clamp(Pos2::ZERO, most.max(Pos2::ZERO));
            Rect::from_min_size(min, vec2(area.width(), area.height()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(a: f32, b: f32, c: f32, d: f32) -> Rect {
        Rect::from_min_max(pos2(a, b), pos2(c, d))
    }

    #[test]
    fn only_sizes_that_fit_are_offered() {
        let names = |w, h| sizes(w, h).iter().map(|s| s.0).collect::<Vec<_>>();
        assert_eq!(names(200., 200.), [WHOLE, "A6", "10 × 15 cm"]);
        assert_eq!(
            names(215.9, 297.),
            [WHOLE, "A4", "Letter", "A5", "A6", "10 × 15 cm"]
        );
        assert_eq!(names(10., 10.), [WHOLE]);
        let all = sizes(210., 297.);
        assert_eq!(name(&all, whole()), WHOLE);
        assert_eq!(name(&all, rect(0.1, 0., 1., 1.)), OWN);
        assert_eq!(
            millimetres(rect(0.5, 0., 1., 0.5), 200., 100.),
            [100., 0., 100., 50.]
        );
    }

    #[test]
    fn a_frame_stays_on_the_glass() {
        let reach = vec2(0.05, 0.05);
        let frame = rect(0.2, 0.2, 0.6, 0.6);
        let corner = take(frame, pos2(0.61, 0.59), reach);
        assert_eq!(corner, Drag::Corner(pos2(0.2, 0.2)));
        assert_eq!(
            dragged(frame, corner, pos2(2., 0.8)),
            rect(0.2, 0.2, 1., 0.8)
        );
        // A slip does not make it vanish.
        assert_eq!(dragged(frame, corner, pos2(0.21, 0.9)), frame);
        let moved = take(frame, pos2(0.4, 0.4), reach);
        let there = dragged(frame, moved, pos2(5., 0.));
        assert!((there.min.x - 0.6).abs() < 1e-6 && there.min.y == 0.);
        assert_eq!(
            take(whole(), pos2(0.5, 0.5), reach),
            Drag::New(pos2(0.5, 0.5))
        );
    }
}
