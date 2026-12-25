//! The grid of tiles, and the edit mode that changes it.
use super::{Kind, State, Tiles, lock};
use crate::Action;
use eframe::egui::{
    self, Align2, CursorIcon, Key, Modifiers, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, WidgetInfo, WidgetType, pos2, vec2,
};
use wiz_ui::{Button, Icon, Tile, fonts, icons, palette};

const COLUMNS: usize = 3;
const SIDE: f32 = 96.0;
const GAP: f32 = 10.0;
/// The remove mark in the corner of a tile.
const MARK: f32 = 28.0;

/// Where the tile at `index` goes in a grid that is `width` wide.
fn cell(index: usize, width: f32) -> Rect {
    let spread = (width - SIDE * COLUMNS as f32) / (COLUMNS - 1) as f32;
    let at = vec2(
        (index % COLUMNS) as f32 * (SIDE + spread.max(0.0)),
        (index / COLUMNS) as f32 * (SIDE + GAP),
    );
    Rect::from_min_size(at.to_pos2(), vec2(SIDE, SIDE))
}

fn grid_height(tiles: usize) -> f32 {
    let rows = tiles.div_ceil(COLUMNS);
    (rows as f32 * (SIDE + GAP) - GAP).max(0.0)
}

/// A tile that is being arranged: its picture and name, and nothing to switch.
/// A dimmed `Tile` is too faint to tell apart.
fn card(ui: &Ui, rect: Rect, kind: Kind) {
    let colors = palette(ui.ctx());
    ui.painter().rect(
        rect,
        12.0,
        colors.surface,
        Stroke::new(1.0_f32, colors.line),
        StrokeKind::Inside,
    );
    let icon = Rect::from_center_size(rect.center() - vec2(0.0, 10.0), vec2(24.0, 24.0));
    icons::paint(ui.painter(), icon, kind.icon(), colors.text, colors.text);
    ui.painter().text(
        rect.center() + vec2(0.0, 18.0),
        Align2::CENTER_CENTER,
        kind.name(),
        fonts::font(ui.ctx(), 12.0, fonts::LABEL),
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
    let row = COLUMNS as isize;
    let moves = [
        (Key::ArrowLeft, -1),
        (Key::ArrowRight, 1),
        (Key::ArrowUp, -row),
        (Key::ArrowDown, row),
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
    /// Draws from the cursor down and returns the page a strip asked for.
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
            ui.allocate_exact_size(vec2(width, grid_height(states.len())), Sense::hover());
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
        let details = format!("{} settings", kind.name());
        let builder = UiBuilder::new().max_rect(rect).id_salt(kind);
        let tile = ui
            .scope_builder(builder, |ui| {
                Tile::new(kind.icon(), state.label, &mut on)
                    .details(&details)
                    .show(ui)
            })
            .inner;
        if tile.response.changed() {
            self.press(ui.ctx(), kind);
        }
        tile.details
            .is_some_and(|strip| strip.clicked())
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
                .rect_stroke(rect, 12.0, Stroke::new(2.0_f32, accent), StrokeKind::Inside);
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
        let corner = Rect::from_min_size(pos2(rect.right() - MARK, rect.top()), vec2(MARK, MARK));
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
            ui.label(RichText::new("Every tile is shown.").small().color(muted));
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
    fn tiles_fill_rows_of_three() {
        assert_eq!(cell(0, 319.0).min, pos2(0.0, 0.0));
        assert_eq!(cell(2, 319.0).right(), 319.0);
        assert_eq!(cell(3, 319.0).min, pos2(0.0, SIDE + GAP));
        assert_eq!(grid_height(0), 0.0);
        assert_eq!(grid_height(3), SIDE);
        assert_eq!(grid_height(8), 3.0 * SIDE + 2.0 * GAP);
    }
}
