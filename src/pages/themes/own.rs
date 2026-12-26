//! A color of one's own, chosen by its hue, written, or taken from a picture.
use crate::{
    center,
    desktop::colors,
    looks::{from_hex, to_hex},
    model::Model,
};
use eframe::egui::{
    self, Color32, Id, Key, Mesh, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui,
    ecolor::Hsva, pos2, vec2,
};
use wiz_ui::theme;

const LABEL: &str = "Your own color";

/// As bright and as pale as the themes. What is too pale to be read becomes
/// darker by itself in the light look.
fn from_hue(hue: f32) -> Color32 {
    Hsva::new(hue, 0.5, 1., 1.).into()
}

pub(super) fn color(ui: &mut Ui, m: &mut Model) {
    let ctx = ui.ctx().clone();
    let look = theme::look(&ctx);
    let accent = look.accent.unwrap_or(colors().accent);
    let typing = Id::new("own accent color");
    center::row(ui, LABEL, "", |ui| {
        let typed: Option<String> = ctx.data(|data| data.get_temp(typing));
        let mut text = typed.unwrap_or_else(|| to_hex(accent));
        let field = ui.add(
            wiz_ui::text_edit(ui, &mut text).desired_width(82. * crate::sizes::text(ui.ctx())),
        );
        if field.changed() {
            ctx.data_mut(|data| data.insert_temp(typing, text.clone()));
            if let Some(color) = from_hex(&text) {
                m.choose_accent(&ctx, color);
            }
        }
        if field.lost_focus() {
            ctx.data_mut(|data| data.remove_temp::<String>(typing));
        }
        let mut hue = Hsva::from(accent).h;
        let strip = hues(ui, &mut hue, ui.available_width().min(300.) - 90.);
        // Other apps follow when the button is let go.
        if strip.dragged() {
            let accent = Some(from_hue(hue));
            theme::apply_look(
                &ctx,
                wiz_ui::Product::ShellWiz,
                wiz_ui::Look { accent, ..look },
            );
        } else if strip.changed() || strip.drag_stopped() {
            m.choose_accent(&ctx, from_hue(hue));
        }
    });
}

#[cfg(any(windows, target_os = "linux"))]
pub(super) fn from_picture(ui: &mut Ui, m: &mut Model) {
    let label = "Color from the desktop picture";
    let mut on = m.appearance.accent_from_picture;
    let before = on;
    center::row(ui, label, "A gray picture changes nothing.", |ui| {
        center::switch(ui, &mut on, label);
    });
    if on == before {
        return;
    }
    let ctx = ui.ctx();
    if on {
        m.appearance.accent_from_picture = true;
        m.follow_brightness(ctx);
    } else {
        // Back to the theme that was shared before.
        let theme = theme::selected(ctx);
        m.choose_colors(ctx, theme);
    }
}

/// All hues beside each other, with a mark on the chosen one.
fn hues(ui: &mut Ui, hue: &mut f32, width: f32) -> Response {
    let size = vec2(width.max(80.), wiz_ui::CONTROL_HEIGHT);
    let (place, mut response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let strip = Rect::from_center_size(place.center(), vec2(size.x - 14., 14.));
    if let Some(at) = response.interact_pointer_pos()
        && (response.clicked() || response.dragged())
    {
        *hue = ((at.x - strip.left()) / strip.width()).clamp(0., 0.999);
        response.mark_changed();
    }
    if response.has_focus() {
        let step = |key| ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key));
        let by = f32::from(step(Key::ArrowRight)) - f32::from(step(Key::ArrowLeft));
        if by != 0. {
            *hue = (*hue + by / 72.).rem_euclid(1.);
            response.mark_changed();
        }
        // The arrows belong to the strip while it has the focus.
        ui.memory_mut(|memory| {
            let filter = egui::EventFilter {
                horizontal_arrows: true,
                ..Default::default()
            };
            memory.set_focus_lock_filter(response.id, filter);
        });
    }
    let value = f64::from((*hue * 360.).round());
    response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), value, LABEL));
    // What each hue becomes, so that it can be read in this look.
    let look = theme::look(ui.ctx());
    let shown = |hue: f32| {
        let accent = Some(from_hue(hue));
        super::in_look(ui.ctx(), wiz_ui::Look { accent, ..look }).accent
    };
    let painter = ui.painter();
    let mut mesh = Mesh::default();
    const STEPS: u32 = 36;
    for step in 0..=STEPS {
        let part = step as f32 / STEPS as f32;
        let x = strip.left() + strip.width() * part;
        let color = shown(part.min(0.999));
        mesh.colored_vertex(pos2(x, strip.top()), color);
        mesh.colored_vertex(pos2(x, strip.bottom()), color);
        if step > 0 {
            let at = step * 2;
            mesh.add_triangle(at - 2, at - 1, at);
            mesh.add_triangle(at - 1, at, at + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
    let line = if response.has_focus() {
        colors().accent
    } else {
        colors().line
    };
    let stroke = Stroke::new(1.0_f32, line);
    painter.rect_stroke(strip, 0, stroke, StrokeKind::Outside);
    let at = pos2(strip.left() + strip.width() * *hue, strip.center().y);
    painter.circle(at, 9., shown(*hue), Stroke::new(2.0_f32, colors().strong()));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_finds_the_hue_of_its_own_colors() {
        for hue in [0., 0.2, 0.55, 0.9] {
            assert!((Hsva::from(from_hue(hue)).h - hue).abs() < 0.01, "{hue}");
        }
    }
}
