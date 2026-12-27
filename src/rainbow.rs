//! A small surprise: type "rainbow" in Start.
use eframe::egui::{self, Color32, Context, Id, Mesh, Rect, Ui, ViewportId, ecolor::Hsva, pos2};
use std::time::{Duration, Instant};

const LENGTH: f32 = 20.;
const FADE: f32 = 1.2;
const STEPS: u32 = 120;

fn id() -> Id {
    Id::new("rainbow")
}

/// Starts the wave when this is the word.
pub fn hear(ctx: &Context, word: &str) {
    if word.trim().eq_ignore_ascii_case("rainbow") && crate::motion::on(ctx) {
        ctx.data_mut(|data| data.insert_temp(id(), Instant::now()));
        ctx.request_repaint_of(ViewportId::ROOT);
    }
}

/// Paints the wave behind the taskbar while it lasts.
pub fn paint(ui: &Ui, bar: Rect) {
    let Some(started) = ui.data(|data| data.get_temp::<Instant>(id())) else {
        return;
    };
    let time = started.elapsed().as_secs_f32();
    let Some(strength) = strength(time) else {
        ui.data_mut(|data| data.remove::<Instant>(id()));
        return;
    };
    let mut wave = Mesh::default();
    for step in 0..=STEPS {
        let along = step as f32 / STEPS as f32;
        let x = bar.left() + bar.width() * along;
        let crest = bar.top() + 5. + 4. * (along * 38. + time * 4.).sin();
        let hue = (along * 1.5 + time * 0.2).fract();
        let color = Color32::from(Hsva::new(hue, 0.7, 0.5, 1.)).gamma_multiply(strength);
        wave.colored_vertex(pos2(x, crest), color);
        wave.colored_vertex(pos2(x, bar.bottom()), color);
        if step > 0 {
            let corner = step * 2;
            wave.add_triangle(corner - 2, corner - 1, corner);
            wave.add_triangle(corner - 1, corner, corner + 1);
        }
    }
    ui.painter().add(egui::Shape::mesh(wave));
    ui.ctx().request_repaint_after(Duration::from_millis(33));
}

/// Fades in and out. `None` when it is over.
fn strength(time: f32) -> Option<f32> {
    (time < LENGTH).then(|| (time.min(LENGTH - time) / FADE).clamp(0., 1.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_word_starts_it_and_it_ends() {
        let ctx = Context::default();
        let running = || ctx.data(|data| data.get_temp::<Instant>(id())).is_some();
        hear(&ctx, "rain");
        assert!(!running());
        hear(&ctx, " Rainbow ");
        assert!(running());
        assert_eq!(strength(0.), Some(0.));
        assert_eq!(strength(10.), Some(1.));
        assert_eq!(strength(LENGTH), None);
    }
}
