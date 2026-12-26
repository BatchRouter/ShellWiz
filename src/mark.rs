//! Shows where an option is, after search has opened its page.
use eframe::egui::{Align, Context, Id, Rect, Stroke, StrokeKind, Ui, vec2};
use std::time::{Duration, Instant};

/// How long a page may take until it has the option.
const PATIENCE: Duration = Duration::from_secs(8);
/// What is above the option can still open or load in this time.
const SETTLING: Duration = Duration::from_millis(400);
const SHOWN: Duration = Duration::from_millis(1800);
const FADING: Duration = Duration::from_millis(300);

/// An option on a page of the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// The card it is on, or nothing where the page has no second one like it.
    pub card: &'static str,
    pub title: &'static str,
}

#[derive(Clone, Copy)]
struct Mark {
    place: Place,
    asked: Instant,
    seen: Option<Instant>,
}

fn id() -> Id {
    Id::new("marked option")
}

pub fn set(ctx: &Context, place: Place) {
    let mark = Mark {
        place,
        asked: Instant::now(),
        seen: None,
    };
    ctx.data_mut(|data| data.insert_temp(id(), mark));
}

/// The option that is looked for, so that its page can open what hides it.
#[cfg(target_os = "linux")]
pub fn wanted(ctx: &Context) -> Option<Place> {
    let mark: Mark = ctx.data(|data| data.get_temp(id()))?;
    Some(mark.place)
}

/// Called with every option that was just drawn.
pub fn show(ui: &Ui, card: &str, title: &str, area: Rect) {
    crate::access::row(area, title);
    let Some(mut mark) = ui.data(|data| data.get_temp::<Mark>(id())) else {
        return;
    };
    let now = Instant::now();
    if mark.seen.is_none() && now - mark.asked > PATIENCE {
        ui.data_mut(|data| data.remove::<Mark>(id()));
        return;
    }
    if (mark.place.card, mark.place.title) != (card, title) {
        return;
    }
    let age = now - *mark.seen.get_or_insert(now);
    if age > SHOWN + FADING {
        ui.data_mut(|data| data.remove::<Mark>(id()));
        return;
    }
    ui.data_mut(|data| data.insert_temp(id(), mark));
    if age < SETTLING {
        ui.scroll_to_rect(area, Some(Align::Center));
    }
    let light = if crate::motion::on(ui.ctx()) {
        1. - age.saturating_sub(SHOWN).as_secs_f32() / FADING.as_secs_f32()
    } else {
        1.
    };
    let accent = wiz_ui::palette(ui.ctx()).accent;
    ui.painter().rect(
        area.expand2(vec2(6., 3.)),
        6,
        accent.gamma_multiply(0.14 * light),
        Stroke::new(1.5_f32, accent.gamma_multiply(light)),
        StrokeKind::Inside,
    );
    if age < SETTLING || age > SHOWN {
        ui.ctx().request_repaint();
    } else {
        ui.ctx().request_repaint_after(SHOWN - age);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;

    #[test]
    fn only_the_option_that_was_asked_for_is_marked() {
        let place = Place {
            card: "Touchpad",
            title: "Speed",
        };
        let ctx = Context::default();
        let area = Rect::from_min_size(pos2(0., 0.), vec2(100., 30.));
        let seen = |ctx: &Context| {
            let mark = ctx.data(|data| data.get_temp::<Mark>(id()));
            mark.is_some_and(|mark| mark.seen.is_some())
        };
        set(&ctx, place);
        let _ = ctx.run_ui(Default::default(), |ui| {
            show(ui, "Mouse", "Speed", area);
            show(ui, "", "Speed", area);
        });
        assert!(!seen(&ctx));
        let _ = ctx.run_ui(Default::default(), |ui| show(ui, "Touchpad", "Speed", area));
        assert!(seen(&ctx));
    }
}
