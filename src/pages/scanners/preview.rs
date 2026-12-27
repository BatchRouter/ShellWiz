//! The quick look, with a frame that can be dragged.
use super::area::{self, Drag};
use eframe::egui::{
    Color32, CursorIcon, Rect, Sense, Stroke, StrokeKind, TextureHandle, Ui, WidgetInfo,
    WidgetType, pos2, vec2,
};

const LARGEST: f32 = 420.;
/// How near a corner counts as on it.
const REACH: f32 = 16.;

pub fn show(ui: &mut Ui, picture: &TextureHandle, area: &mut Rect, held: &mut Option<Drag>) {
    let size = picture.size_vec2();
    let scale = (LARGEST / size.y)
        .min(ui.available_width() / size.x)
        .min(LARGEST / size.x);
    let (rect, response) = ui.allocate_exact_size(size * scale, Sense::click_and_drag());
    response.widget_info(|| {
        WidgetInfo::labeled(WidgetType::Image, true, "Preview, drag to choose a part")
    });
    let share = |at: eframe::egui::Pos2| ((at - rect.min) / rect.size()).to_pos2();
    let reach = vec2(REACH, REACH) / rect.size();
    if response.drag_started()
        && let Some(at) = ui.input(|input| input.pointer.press_origin())
    {
        *held = Some(area::take(*area, share(at), reach));
    }
    if let (Some(drag), Some(at)) = (*held, response.interact_pointer_pos()) {
        *area = area::dragged(*area, drag, share(at));
    }
    if response.drag_stopped() {
        *held = None;
    }
    let painter = ui.painter_at(rect.expand(6.));
    let all = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
    painter.image(picture.id(), rect, all, Color32::WHITE);
    let at = |share: eframe::egui::Pos2| rect.min + share.to_vec2() * rect.size();
    let frame = Rect::from_min_max(at(area.min), at(area.max));
    let shade = Color32::from_black_alpha(120);
    for part in [
        Rect::from_min_max(rect.min, pos2(rect.right(), frame.top())),
        Rect::from_min_max(pos2(rect.left(), frame.bottom()), rect.max),
        Rect::from_min_max(pos2(rect.left(), frame.top()), frame.left_bottom()),
        Rect::from_min_max(frame.right_top(), pos2(rect.right(), frame.bottom())),
    ] {
        painter.rect_filled(part, 0., shade);
    }
    let accent = wiz_ui::palette(ui.ctx()).accent;
    let line = Stroke::new(2.0_f32, accent);
    painter.rect_stroke(frame, 0., line, StrokeKind::Inside);
    for corner in [
        frame.left_top(),
        frame.right_top(),
        frame.left_bottom(),
        frame.right_bottom(),
    ] {
        painter.circle_filled(corner, 5., accent);
    }
    response.on_hover_cursor(CursorIcon::Crosshair);
}
