//! A new page comes in from the side of the list it is on, seen from the page
//! before it. Only the new page is drawn, and its clicks count at once.
use eframe::egui::{Id, Ui, Vec2, emath::TSTransform, vec2};
use wiz_ui::motion;

const FAR: f32 = 32.;
/// The settings view lifts every new page into place from this far below. It is
/// taken back here, so that the page only moves sideways.
const LIFT: f32 = 10.;

/// Draws the page that has this place in the list.
pub fn show(ui: &mut Ui, place: usize, page: impl FnOnce(&mut Ui)) {
    let id = Id::new("settings page side");
    let side = ui.data_mut(|data| {
        let last = data.get_temp_mut_or_insert_with(id, || (place, 0.));
        if last.0 != place {
            *last = (place, side(last.0, place));
        }
        last.1
    });
    let progress = motion::enter(ui.ctx(), id, place);
    let transform = TSTransform::from_translation(offset(side, progress));
    ui.with_visual_transform(transform, page);
}

/// 1 for a page further down the list, which comes from the right, and -1 for
/// one further up.
fn side(from: usize, to: usize) -> f32 {
    if to > from { 1. } else { -1. }
}

/// Where the page is drawn, seen from its place.
fn offset(side: f32, progress: f32) -> Vec2 {
    if side == 0. {
        return Vec2::ZERO;
    }
    vec2(side * FAR, -LIFT) * (1. - progress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, RawInput};

    #[test]
    fn a_page_comes_from_the_side_it_is_on() {
        assert_eq!((side(2, 5), side(5, 2)), (1., -1.));
        assert_eq!(offset(1., 0.), vec2(FAR, -LIFT));
        assert_eq!(offset(-1., 0.5), vec2(-FAR, -LIFT) / 2.);
        assert_eq!(offset(1., 1.), Vec2::ZERO);
        // The first page that is shown does not move.
        assert_eq!(offset(0., 0.), Vec2::ZERO);
    }

    /// How far a button of the page is drawn from where it takes clicks.
    fn drawn(context: &Context, time: f64, place: usize) -> f32 {
        let input = RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut wanted = 0.;
        let output = context.run_ui(input, |ui| {
            show(ui, place, |ui| {
                let (area, _) =
                    ui.allocate_exact_size(vec2(40., 40.), eframe::egui::Sense::click());
                wanted = area.left();
                ui.painter()
                    .rect_filled(area, 0, eframe::egui::Color32::RED);
            });
        });
        let eframe::egui::Shape::Rect(shape) = &output.shapes[0].shape else {
            panic!("The page draws one rectangle");
        };
        shape.rect.left() - wanted
    }

    #[test]
    fn it_moves_only_after_a_change_and_never_without_animations() {
        let context = Context::default();
        context.global_style_mut(|style| style.animation_time = motion::LENGTH);
        assert_eq!(drawn(&context, 0., 3), 0.);
        assert!(drawn(&context, 1., 4) > 0.);
        assert_eq!(drawn(&context, 2., 4), 0.);
        assert!(drawn(&context, 3., 1) < 0.);
        context.global_style_mut(|style| style.animation_time = 0.);
        assert_eq!(drawn(&context, 4., 6), 0.);
    }
}
