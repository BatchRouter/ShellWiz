//! A question that opens inside a page, in place of a row or below it.
use eframe::egui::{Id, Rect, Ui, UiBuilder, scroll_area::ScrollAnimation, vec2};
use std::hash::Hash;
use wiz_ui::motion;

/// What was drawn the last time.
#[derive(Clone, Copy)]
struct Drawn {
    pass: u64,
    asked: bool,
    moving: bool,
    /// The height before the last change, and the one that was shown last.
    from: f32,
    height: f32,
}

/// Draws `contents`, which is the question while `asked` and otherwise what
/// was there before it, if anything. The height goes smoothly from one to the
/// other, so that what follows moves along. A new question is scrolled into
/// view.
pub fn question<R>(
    ui: &mut Ui,
    key: impl Hash,
    asked: bool,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let id = ui.id().with(Id::new(key));
    let progress = motion::enter(ui.ctx(), id, asked);
    let pass = ui.ctx().cumulative_pass_nr();
    // What was not on the screen a moment ago does not move.
    let last = ui
        .data(|data| data.get_temp::<Drawn>(id))
        .filter(|last| last.pass + 1 >= pass);
    let changed = last.is_some_and(|last| last.asked != asked);
    let moving = progress < 1. && (changed || last.is_some_and(|last| last.moving));
    let progress = if moving { progress } else { 1. };
    let from = last.map_or(0., |last| if changed { last.height } else { last.from });

    let area = ui.available_rect_before_wrap();
    let mut child = ui.new_child(UiBuilder::new().id_salt(id).max_rect(area));
    if moving && let Some(last) = last {
        let mut clip = child.clip_rect();
        clip.max.y = clip.max.y.min(area.top() + last.height);
        child.set_clip_rect(clip);
        child.multiply_opacity(progress);
    }
    let result = contents(&mut child);
    let size = child.min_rect().size();
    let height = if moving {
        from + (size.y - from) * progress
    } else {
        size.y
    };
    if moving || size.y > 0. {
        ui.allocate_space(vec2(size.x, height));
        // The gap after it comes and goes with it, so the rest does not jump.
        let gap = ui.spacing().item_spacing.y;
        if size.y == 0. {
            ui.add_space(-gap * progress);
        } else if from == 0. {
            ui.add_space(-gap * (1. - progress));
        }
    }
    if asked && (moving || changed) {
        let area = Rect::from_min_size(area.min, vec2(size.x, height));
        ui.scroll_to_rect_animation(area, None, ScrollAnimation::none());
    }
    let drawn = Drawn {
        pass,
        asked,
        moving,
        from,
        height,
    };
    ui.data_mut(|data| data.insert_temp(id, drawn));
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Context, RawInput};

    /// Draws a row of `row` points that a question of 100 takes the place of,
    /// and returns where what follows begins.
    fn below(context: &Context, time: f64, row: f32, asked: bool) -> f32 {
        let input = RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut top = 0.;
        let _ = context.run_ui(input, |ui| {
            ui.spacing_mut().item_spacing.y = 8.;
            question(ui, "test", asked, |ui| {
                let height = if asked { 100. } else { row };
                if height > 0. {
                    ui.allocate_space(vec2(50., height));
                }
            });
            top = ui.cursor().top();
        });
        top
    }

    fn moving() -> Context {
        let context = Context::default();
        context.global_style_mut(|style| style.animation_time = motion::LENGTH);
        context
    }

    #[test]
    fn a_question_below_a_row_grows_and_shrinks() {
        let context = moving();
        let closed = below(&context, 0., 0., false);
        assert_eq!(below(&context, 0.02, 0., false), closed);
        let first = below(&context, 0.04, 0., true);
        assert!(first > closed && first < closed + 108., "{first}");
        assert_eq!(below(&context, 1., 0., true), closed + 108.);
        let going = below(&context, 1.02, 0., false);
        assert!(going > closed && going < closed + 108., "{going}");
        assert_eq!(below(&context, 2., 0., false), closed);
    }

    #[test]
    fn a_question_in_place_of_a_row_goes_from_one_height_to_the_other() {
        let context = moving();
        let with_row = below(&context, 0., 40., false);
        let first = below(&context, 0.02, 40., true);
        assert!(first > with_row && first < with_row + 60., "{first}");
        assert_eq!(below(&context, 1., 40., true), with_row + 60.);
        assert!(below(&context, 1.02, 40., false) > with_row);
        assert_eq!(below(&context, 2., 40., false), with_row);
    }

    #[test]
    fn without_animations_it_is_there_in_the_same_frame() {
        let context = Context::default();
        context.global_style_mut(|style| style.animation_time = 0.);
        let closed = below(&context, 0., 0., false);
        assert_eq!(below(&context, 1., 0., true), closed + 108.);
        assert_eq!(below(&context, 2., 0., false), closed);
    }
}
