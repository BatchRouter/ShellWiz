//! What the edit mode draws over the widgets: the list to add from, and each
//! widget's cross and sizes.
use super::{
    layout::{Kind, Size},
    *,
};
use eframe::egui::{self, CursorIcon, Key, Modifiers, Sense, Ui, UiBuilder};
use wiz_ui::{Button, Icon};

/// What the person did to one display in one frame.
pub enum Change {
    Add(Kind),
    Remove(Kind),
    Resize(Kind, Size),
    /// Dragged by so much, and let go of or not.
    Drag(Kind, Vec2, bool),
    Done,
}

/// The bar with the widgets that can be added, at the top of a display.
pub fn list(ui: &mut Ui, area: Rect, missing: &[Kind], name: &str) -> Option<Change> {
    let width = (area.width() - 32.).min(660.);
    let rect = Rect::from_min_size(
        pos2(area.center().x - width / 2., area.top() + 16.),
        vec2(width, area.height() - 32.),
    );
    let mut change = None;
    let builder = UiBuilder::new().max_rect(rect).id_salt(("add", name));
    ui.scope_builder(builder, |ui| {
        egui::Frame::popup(ui.style())
            .inner_margin(12)
            .show(ui, |ui| {
                ui.set_width(width - 26.);
                ui.label(fonts::heading(ui.ctx(), "Edit widgets"));
                if missing.is_empty() {
                    ui.weak("Every widget is here.");
                }
                ui.horizontal_wrapped(|ui| {
                    for &kind in missing {
                        if ui.add(Button::secondary(Icon::Plus, kind.name())).clicked() {
                            change = Some(Change::Add(kind));
                        }
                    }
                    if ui.add(Button::primary(Icon::Check, "Done")).clicked() {
                        change = Some(Change::Done);
                    }
                });
            });
    });
    change
}

/// Under the widget's own controls, so that those still get their clicks.
pub fn handle(ui: &mut Ui, rect: Rect, kind: Kind, name: &str) -> Option<Change> {
    let id = ui.id().with(("move", name, kind.name()));
    let handle = ui.interact(rect, id, Sense::click_and_drag());
    let label = format!("Move {}", kind.name());
    handle.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    let dragged = handle.dragged() || handle.drag_stopped();
    if dragged {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    } else if handle.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }
    // The button is up in the frame in which the drag ends, so the distance is
    // kept from the frames before.
    if let Some(by) = handle.total_drag_delta() {
        ui.data_mut(|data| data.insert_temp(id, by));
    }
    let by = ui
        .data(|data| data.get_temp::<Vec2>(id))
        .unwrap_or_default();
    if handle.drag_stopped() {
        ui.data_mut(|data| data.remove::<Vec2>(id));
    }
    let by_key = handle.has_focus().then(|| key_step(ui)).flatten();
    if let Some(step) = by_key {
        return Some(Change::Drag(kind, step, true));
    }
    dragged.then(|| Change::Drag(kind, by, handle.drag_stopped()))
}

/// Ctrl and an arrow move a widget by one step of its grid.
fn key_step(ui: &Ui) -> Option<Vec2> {
    let step = super::place::GRID;
    let ways = [
        (Key::ArrowLeft, vec2(-step, 0.)),
        (Key::ArrowRight, vec2(step, 0.)),
        (Key::ArrowUp, vec2(0., -step)),
        (Key::ArrowDown, vec2(0., step)),
    ];
    ui.input_mut(|input| {
        let pressed = |(key, _): &(Key, Vec2)| input.consume_key(Modifiers::CTRL, *key);
        ways.into_iter().find(pressed).map(|(_, way)| way)
    })
}

pub fn chrome(
    ui: &mut Ui,
    rect: Rect,
    area: Rect,
    kind: Kind,
    size: Size,
    name: &str,
) -> Option<Change> {
    let mut change = None;
    ui.painter().rect_stroke(
        rect.expand(2.),
        16,
        Stroke::new(2.0_f32, colors().accent),
        StrokeKind::Outside,
    );
    let corner = Rect::from_center_size(rect.right_top() + vec2(-6., 6.), Vec2::splat(28.));
    let corner = super::place::inside(corner, area);
    let builder = UiBuilder::new()
        .max_rect(corner)
        .id_salt(("cross", name, kind.name()));
    ui.scope_builder(builder, |ui| {
        ui.painter()
            .circle_filled(corner.center(), 14., colors().surface);
        let label = format!("Remove {}", kind.name());
        if ui.put(corner, Button::icon(Icon::Close, &label)).clicked() {
            change = Some(Change::Remove(kind));
        }
    });
    let sizes = [
        (Size::Small, "S", "Small"),
        (Size::Medium, "M", "Medium"),
        (Size::Large, "L", "Large"),
    ];
    // On the top edge, between the name and the value, so that nothing of the
    // widget is hidden.
    let top = (rect.top() - 9.).max(area.top());
    let start = pos2(rect.center().x - 41., top);
    for (index, (value, letter, word)) in sizes.into_iter().enumerate() {
        let at = start + vec2(index as f32 * 28., 0.);
        let button = Rect::from_min_size(at, vec2(26., 22.));
        let id = ui.id().with(("size", name, kind.name(), word));
        let response = ui.interact(button, id, Sense::click());
        let label = format!("{word} {}", kind.name());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, value == size, &label)
        });
        let chosen = value == size;
        let fill = if chosen {
            colors().accent
        } else if response.hovered() {
            colors().hover
        } else {
            colors().surface
        };
        ui.painter().rect_filled(button, 6, fill);
        ui.painter().text(
            button.center(),
            Align2::CENTER_CENTER,
            letter,
            fonts::font(ui.ctx(), 12., fonts::HEADING),
            if chosen { colors().ink } else { colors().text },
        );
        if response.clicked() && !chosen {
            change = Some(Change::Resize(kind, value));
        }
    }
    change
}
