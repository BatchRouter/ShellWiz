//! The switches one below the other, and the edit mode that changes them.
use super::{Kind, State, Tiles, lock};
use crate::{Action, center};
use eframe::egui::{
    self, Align2, CursorIcon, Key, Modifiers, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, WidgetInfo, WidgetType, pos2, vec2,
};
use wiz_ui::{Button, Icon, Row, fonts, icons, palette};

const GAP: f32 = 10.0;
/// The height of a row with two lines, and the room between two of them.
const ROW: f32 = 48.0;
const BETWEEN: f32 = 4.0;
/// The remove mark at the end of a row.
const MARK: f32 = 32.0;

/// Where the row at `index` goes in a list that is `width` wide.
fn cell(index: usize, width: f32) -> Rect {
    let top = index as f32 * (ROW + BETWEEN);
    Rect::from_min_size(pos2(0.0, top), vec2(width, ROW))
}

fn list_height(rows: usize) -> f32 {
    (rows as f32 * (ROW + BETWEEN) - BETWEEN).max(0.0)
}

/// A row that is being arranged: its picture and name, and nothing to switch.
fn card(ui: &Ui, rect: Rect, kind: Kind) {
    let colors = palette(ui.ctx());
    ui.painter().rect_filled(rect, 8.0, colors.surface);
    let icon = Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), vec2(20.0, 20.0));
    icons::paint(ui.painter(), icon, kind.icon(), colors.muted, colors.muted);
    ui.painter().text(
        rect.left_center() + vec2(40.0, 0.0),
        Align2::LEFT_CENTER,
        kind.name(),
        fonts::font(ui.ctx(), 14.0, fonts::LABEL),
        colors.text,
    );
}

/// What the keys ask of the tile that has the focus.
#[derive(Debug, PartialEq, Eq)]
enum Change {
    Move(isize),
    Remove,
}

fn key_change(ui: &Ui) -> Option<Change> {
    let moves = [
        (Key::ArrowLeft, -1),
        (Key::ArrowRight, 1),
        (Key::ArrowUp, -1),
        (Key::ArrowDown, 1),
    ];
    ui.input_mut(|input| {
        for (key, step) in moves {
            if input.consume_key(Modifiers::COMMAND, key) {
                return Some(Change::Move(step));
            }
        }
        (input.consume_key(Modifiers::NONE, Key::Delete)
            || input.consume_key(Modifiers::NONE, Key::Backspace))
        .then_some(Change::Remove)
    })
}

impl Tiles {
    /// Draws from the cursor down and returns the page a row asked for.
    pub fn show(&mut self, ui: &mut Ui) -> Option<Action> {
        let (offered, states) = {
            let shared = lock(&self.shared);
            let states: Vec<_> = shared
                .layout
                .shown(shared.can())
                .into_iter()
                .filter_map(|kind| Some((kind, shared.shown(kind)?)))
                .collect();
            let offered = shared.layout.offered(shared.can());
            (offered, states)
        };
        let width = ui.available_width();
        let (grid, _) =
            ui.allocate_exact_size(vec2(width, list_height(states.len())), Sense::hover());
        let cells: Vec<_> = (0..states.len())
            .map(|index| cell(index, width).translate(grid.min.to_vec2()))
            .collect();
        let mut action = None;
        // Placed by hand, which would move the cursor of `ui` back.
        let mut board = ui.new_child(UiBuilder::new().max_rect(grid));
        for (&(kind, state), &rect) in states.iter().zip(&cells) {
            if self.editing {
                self.editable(&mut board, rect, kind, &states, &cells);
            } else if let Some(page) = self.switchable(&mut board, rect, kind, state) {
                action = Some(page);
            }
        }
        if self.editing {
            self.additions(ui, &offered);
        }
        action
    }

    fn switchable(&self, ui: &mut Ui, rect: Rect, kind: Kind, state: State) -> Option<Action> {
        let mut on = state.on;
        let builder = UiBuilder::new().max_rect(rect).id_salt(kind);
        let row = ui
            .scope_builder(builder, |ui| {
                Row::new(kind.name())
                    .line(state.line(kind))
                    .icon(kind.icon())
                    .clickable()
                    .show_with(ui, |ui| center::switch(ui, &mut on, kind.name()))
            })
            .inner;
        if on != state.on {
            self.press(ui.ctx(), kind);
        }
        row.response
            .clicked()
            .then(|| Action::SettingsPage(kind.page()))
    }

    fn editable(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        kind: Kind,
        states: &[(Kind, State)],
        cells: &[Rect],
    ) {
        card(ui, rect, kind);
        let id = ui.make_persistent_id(("quick-tile", kind.key()));
        let handle = ui.interact(rect, id, Sense::click_and_drag());
        let name = format!("Move {}", kind.name());
        handle.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &name));
        if handle.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if handle.drag_started() {
            self.dragged = Some(kind);
        }
        if handle.clicked() {
            handle.request_focus();
        }
        if handle.has_focus() {
            // Otherwise the arrows move the focus to another tile.
            let arrows = egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(id, arrows));
            match key_change(ui) {
                Some(Change::Move(step)) => {
                    self.edit_layout(|layout, can| layout.move_by(kind, step, can));
                    ui.ctx().request_repaint();
                }
                Some(Change::Remove) => self.remove(ui, kind),
                None => {}
            }
        }
        let pointer = ui.input(|input| input.pointer.interact_pos());
        let target = pointer.and_then(|at| cells.iter().position(|cell| cell.contains(at)));
        let over = self.dragged.is_some() && target.is_some_and(|i| states[i].0 == kind);
        if over || handle.has_focus() {
            let accent = palette(ui.ctx()).accent;
            ui.painter()
                .rect_stroke(rect, 8.0, Stroke::new(2.0_f32, accent), StrokeKind::Inside);
        }
        if self.dragged == Some(kind) {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if handle.drag_stopped() {
                self.dragged = None;
                if let Some(index) = target {
                    let onto = states[index].0;
                    self.edit_layout(|layout, _| layout.move_to(kind, onto));
                    ui.ctx().request_repaint();
                }
            }
        }
        let corner = Rect::from_center_size(
            pos2(rect.right() - MARK * 0.5 - 8.0, rect.center().y),
            vec2(MARK, MARK),
        );
        let label = format!("Remove {}", kind.name());
        let mark = ui.put(corner, Button::icon(Icon::Close, &label));
        if mark.clicked() {
            self.remove(ui, kind);
        }
    }

    fn remove(&self, ui: &Ui, kind: Kind) {
        self.edit_layout(|layout, _| layout.remove(kind));
        ui.ctx().request_repaint();
    }

    fn additions(&self, ui: &mut Ui, offered: &[Kind]) {
        ui.add_space(GAP);
        ui.label(RichText::new("Add").strong());
        if offered.is_empty() {
            let muted = palette(ui.ctx()).muted;
            ui.label(RichText::new("Everything is shown.").small().color(muted));
        }
        ui.horizontal_wrapped(|ui| {
            for &kind in offered {
                if ui.add(Button::secondary(Icon::Plus, kind.name())).clicked() {
                    self.edit_layout(|layout, _| layout.add(kind));
                    ui.ctx().request_repaint();
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_stand_below_each_other() {
        assert_eq!(cell(0, 319.0).min, pos2(0.0, 0.0));
        assert_eq!(cell(2, 319.0).right(), 319.0);
        assert_eq!(cell(3, 319.0).top(), 3.0 * (ROW + BETWEEN));
        assert_eq!(list_height(0), 0.0);
        assert_eq!(list_height(1), ROW);
        assert_eq!(list_height(8), cell(7, 319.0).bottom());
    }

    #[test]
    fn a_row_says_more_than_its_name() {
        let state = |on, label| State { on, label };
        assert_eq!(state(true, "Wi-Fi").line(Kind::Wifi), "On");
        assert_eq!(state(false, "Wi-Fi").line(Kind::Wifi), "Off");
        let saver = state(true, "Power saver");
        assert_eq!(saver.line(Kind::Power), "Power saver");
    }
}
