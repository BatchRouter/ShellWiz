//! Two hands to choose a finger on.
use eframe::egui::{Pos2, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType, pos2, vec2};

/// The names the service uses and the words for people, from the left edge of
/// the drawing to the right.
pub const FINGERS: [(&str, &str); 10] = [
    ("left-little-finger", "Left little finger"),
    ("left-ring-finger", "Left ring finger"),
    ("left-middle-finger", "Left middle finger"),
    ("left-index-finger", "Left index finger"),
    ("left-thumb", "Left thumb"),
    ("right-thumb", "Right thumb"),
    ("right-index-finger", "Right index finger"),
    ("right-middle-finger", "Right middle finger"),
    ("right-ring-finger", "Right ring finger"),
    ("right-little-finger", "Right little finger"),
];

pub fn words(finger: &str) -> &str {
    let found = FINGERS.iter().find(|(name, _)| *name == finger);
    found.map_or("A finger", |(_, words)| words)
}

const SIZE: (f32, f32) = (430., 150.);
const WIDE: f32 = 30.;

/// Where each finger is, in the drawing. The right hand mirrors the left.
fn place(index: usize) -> Rect {
    // Little, ring, middle, index and thumb: left, top and bottom.
    const LEFT: [(f32, f32, f32); 5] = [
        (10., 40., 108.),
        (44., 18., 104.),
        (78., 6., 102.),
        (112., 20., 104.),
        (156., 78., 138.),
    ];
    let (x, top, bottom) = LEFT[if index < 5 { index } else { 9 - index }];
    let x = if index < 5 { x } else { SIZE.0 - x - WIDE };
    Rect::from_min_max(pos2(x, top), pos2(x + WIDE, bottom))
}

fn palm(left: bool) -> Rect {
    let x = if left { 10. } else { SIZE.0 - 10. - 176. };
    Rect::from_min_size(pos2(x, 96.), vec2(176., 50.))
}

/// The finger that was clicked. Saved ones are filled.
pub fn show(ui: &mut Ui, saved: &[String], chosen: Option<usize>) -> Option<usize> {
    let (area, _) = ui.allocate_exact_size(vec2(SIZE.0, SIZE.1), Sense::hover());
    let origin: Pos2 = area.min;
    let colors = wiz_ui::palette(ui.ctx());
    let edge = Stroke::new(1.0_f32, colors.muted);
    for left in [true, false] {
        let rect = palm(left).translate(origin.to_vec2());
        ui.painter()
            .rect(rect, 22., colors.surface, edge, StrokeKind::Inside);
    }
    let mut clicked = None;
    for (index, (name, words)) in FINGERS.iter().enumerate() {
        let rect = place(index).translate(origin.to_vec2());
        let response = ui.interact(rect, ui.id().with(name), Sense::click());
        let there = saved.iter().any(|finger| finger == name);
        let selected = chosen == Some(index);
        response.widget_info(|| {
            WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), selected, *words)
        });
        let fill = if selected {
            colors.accent
        } else if there {
            colors.active
        } else if response.hovered() {
            colors.hover
        } else {
            colors.surface
        };
        let line = if response.has_focus() || there {
            Stroke::new(2.0_f32, colors.accent)
        } else {
            edge
        };
        ui.painter()
            .rect(rect, WIDE / 2., fill, line, StrokeKind::Inside);
        if there {
            let at = rect.center_top() + vec2(0., 14.);
            let ink = if selected { colors.ink } else { colors.accent };
            ui.painter().circle_filled(at, 4., ink);
        }
        if response.on_hover_text(*words).clicked() {
            clicked = Some(index);
        }
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingers_do_not_cover_each_other() {
        for a in 0..10 {
            assert!(Rect::from_min_size(Pos2::ZERO, vec2(SIZE.0, SIZE.1)).contains_rect(place(a)));
            for b in a + 1..10 {
                assert!(!place(a).intersects(place(b)), "{a} and {b}");
            }
        }
        assert_eq!(words("right-thumb"), "Right thumb");
        assert_eq!(words("nose"), "A finger");
    }
}
