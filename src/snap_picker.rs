//! The snap layouts panel above the taskbar.
use crate::{
    Action,
    layouts::{self, OPTIONS},
    tray,
};
use eframe::egui::{
    self, Align2, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType, vec2,
};
use wiz_ui::fonts;

pub const SIZE: (f32, f32) = (564., 262.);
const COLUMNS: usize = 5;

pub fn show(ui: &mut Ui) -> Option<Action> {
    let palette = wiz_ui::palette(ui.ctx());
    let bounds = ui.max_rect();
    tray::draw_surface(ui.painter(), bounds, bounds.bottom());
    ui.painter().text(
        bounds.left_top() + vec2(18., 25.),
        Align2::LEFT_CENTER,
        "Snap this window",
        fonts::font(ui.ctx(), 15., fonts::HEADING),
        palette.text,
    );
    let area = Rect::from_min_max(
        bounds.left_top() + vec2(14., 46.),
        bounds.right_bottom() - vec2(14., 12.),
    );
    let gap = 7.;
    let rows = OPTIONS.len().div_ceil(COLUMNS);
    let size = vec2(
        (area.width() - gap * (COLUMNS - 1) as f32) / COLUMNS as f32,
        (area.height() - gap * (rows - 1) as f32) / rows as f32,
    );
    let mut chosen = None;
    for (index, (command, label)) in OPTIONS.into_iter().enumerate() {
        let cell = vec2((index % COLUMNS) as f32, (index / COLUMNS) as f32);
        let tile = Rect::from_min_size(area.min + cell * (size + vec2(gap, gap)), size);
        let response = ui.interact(tile, ui.id().with(label), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
        if index == 0 && ui.memory(|memory| memory.focused().is_none()) {
            response.request_focus();
        }
        let selected = response.hovered() || response.has_focus();
        let (fill, line) = if selected {
            (palette.accent.gamma_multiply(0.18), palette.accent)
        } else {
            (palette.surface, palette.line)
        };
        ui.painter().rect(
            tile,
            8,
            fill,
            Stroke::new(1.0_f32, line),
            StrokeKind::Inside,
        );
        let screen = Rect::from_center_size(tile.center() - vec2(0., 9.), vec2(44., 26.));
        ui.painter().rect_stroke(
            screen,
            3,
            Stroke::new(1.0_f32, palette.muted),
            StrokeKind::Inside,
        );
        // Restore has no fixed place, so it shows a smaller window.
        let zone = layouts::zone(command, [0, 0, 1000, 1000]).unwrap_or([200, 200, 800, 800]);
        let inside = screen.shrink(2.5);
        let at = |x: i32, y: i32| inside.min + vec2(x as f32, y as f32) / 1000. * inside.size();
        ui.painter().rect_filled(
            Rect::from_min_max(at(zone[0], zone[1]), at(zone[2], zone[3])),
            1.5,
            palette.accent,
        );
        ui.painter().text(
            egui::pos2(tile.center().x, tile.bottom() - 11.),
            Align2::CENTER_CENTER,
            label,
            fonts::font(ui.ctx(), 11., fonts::LABEL),
            palette.text,
        );
        if response.clicked() {
            chosen = Some(Action::Snap(command));
        }
    }
    chosen
}
