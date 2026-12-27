//! The menu of a title bar, and the layouts that show over its maximize button.
use eframe::egui::{
    self, Align2, Key, Modifiers, Pos2, Rect, Stroke, Ui, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use wiz_ui::{Icon, fonts};

use super::{at, clipped_text, colors, control, icon, row_background};
use crate::{
    layouts, snap, snap_picker,
    tasks::ops::Op,
    window_sets::{FORGET, KEEP},
};

/// The name of the window it is drawn in. The window manager finds it by that.
pub(crate) const TITLE: &str = "Window menu";

const WIDTH: f32 = 292.0;
const INSET: f32 = 8.0;
const ROW: f32 = 34.0;
const DIVIDER: f32 = 9.0;
const COLUMNS: usize = 4;
const TILE: Vec2 = vec2(64.5, 42.0);
const GAP: f32 = 6.0;
/// How solid a window can be, in percent.
const SOLID: [u8; 4] = [100, 90, 75, 50];

/// The window that the menu is about, as it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct State {
    pub maximized: bool,
    pub on_top: bool,
    /// In percent.
    pub solid: u8,
    /// `None` when it is on all workspaces.
    pub workspace: Option<usize>,
    pub workspaces: usize,
    /// Whether all windows of its app open like one of them. `None` when it has
    /// no app of its own.
    pub kept: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wish {
    Window(Op),
    Snap(snap::Command),
    OnTop(bool),
    Solid(u8),
    /// `None` keeps it on all workspaces.
    MoveTo(Option<usize>),
    /// New windows of its app open like it, or as usual again.
    Keep(bool),
    Dismiss,
}

pub(crate) struct WindowMenu {
    /// The window that it is about.
    pub id: isize,
    /// Where the pointer was.
    from: Pos2,
    /// Only the layouts, from resting on the maximize button.
    pub short: bool,
    place: Option<Rect>,
    /// Whether it had the keyboard already.
    pub shown: bool,
    /// Every menu has a window of its own. In the one of the last menu it would
    /// look as if the keyboard had been there and gone.
    pub window: egui::ViewportId,
}

impl WindowMenu {
    pub fn new(id: isize, from: Pos2, short: bool) -> Self {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        Self {
            id,
            from,
            short,
            place: None,
            shown: false,
            window: egui::ViewportId::from_hash_of((TITLE, COUNT.fetch_add(1, Relaxed))),
        }
    }

    pub fn rect(&self, screen: Rect, state: State) -> Rect {
        let tiles = tiles().count().div_ceil(COLUMNS) as f32;
        let mut height = 2.0 * INSET + tiles * (TILE.y + GAP) - GAP;
        if !self.short {
            height += rows(state).len() as f32 * ROW + 2.0 * DIVIDER + ROW;
        }
        // The layouts hang under the button, the menu starts at the pointer.
        let left = if self.short {
            self.from.x - WIDTH / 2.0
        } else {
            self.from.x
        };
        let room = screen.shrink(INSET);
        let size = vec2(WIDTH, height).min(room.size());
        let left = left.clamp(room.left(), room.right() - size.x);
        let below = self.from.y + if self.short { 20.0 } else { 2.0 };
        let top = below.clamp(room.top(), room.bottom() - size.y);
        Rect::from_min_size(pos2(left.round(), top.round()), size)
    }

    /// Whether the window has to go to a new place.
    pub fn moved_to(&mut self, place: Rect) -> bool {
        self.place.replace(place) != Some(place)
    }

    pub fn show(&mut self, ui: &mut Ui, state: State) -> Option<Wish> {
        let area = ui.max_rect();
        let palette = colors();
        crate::depth::panel(ui.painter(), area, 11.0, palette.panel, palette.line);
        let mut wish = None;
        let mut ids = Vec::new();
        let corner = area.min + Vec2::splat(INSET);
        for (index, (command, label)) in tiles().enumerate() {
            let cell = vec2((index % COLUMNS) as f32, (index / COLUMNS) as f32);
            let tile = Rect::from_min_size(corner + cell * (TILE + Vec2::splat(GAP)), TILE);
            let response = snap_picker::tile(ui, tile, command, label, false);
            ids.push(response.id);
            if response.on_hover_text(label).clicked() {
                wish = Some(Wish::Snap(command));
            }
        }
        if !self.short {
            let lines = tiles().count().div_ceil(COLUMNS) as f32;
            let mut top = corner.y + lines * (TILE.y + GAP) - GAP;
            let painter = ui.painter().clone();
            let divide = |top: &mut f32| {
                let line = area.shrink(INSET).x_range();
                let pen = Stroke::new(1.0_f32, palette.line);
                painter.hline(line, *top + DIVIDER / 2.0, pen);
                *top += DIVIDER;
            };
            divide(&mut top);
            for (label, glyph, does) in rows(state) {
                if matches!(does, Wish::Window(Op::Close)) {
                    wish = wish.or(self.solid(ui, corner.x, top, state, &mut ids));
                    top += ROW;
                    divide(&mut top);
                }
                let row = at(corner.x, top, area.width() - 2.0 * INSET, ROW);
                let response = control(ui, row, ("window-menu", &label), &label);
                ids.push(response.id);
                row_background(ui.painter(), row, &response, false, false);
                let middle = row.left_center() + vec2(16.0, 0.0);
                icon(ui.painter(), middle, 16.0, glyph, palette.text);
                clipped_text(
                    ui.painter(),
                    row.with_min_x(row.left() + 34.0),
                    &label,
                    12.5,
                    fonts::REGULAR,
                    palette.text,
                    egui::Align::Min,
                );
                if response.clicked() {
                    wish = Some(does);
                }
                top += ROW;
            }
        }
        if let Some(id) = walk(ui, &ids) {
            ui.memory_mut(|memory| {
                memory.request_focus(id);
                let arrows = egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                };
                memory.set_focus_lock_filter(id, arrows);
                // egui would take a step of its own.
                memory.move_focus(egui::FocusDirection::None);
            });
        }
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) {
            wish = Some(Wish::Dismiss);
        }
        wish
    }

    /// The row that chooses how much shines through.
    fn solid(
        &self,
        ui: &Ui,
        left: f32,
        top: f32,
        state: State,
        ids: &mut Vec<egui::Id>,
    ) -> Option<Wish> {
        let palette = colors();
        let middle = pos2(left + 16.0, top + ROW / 2.0);
        icon(ui.painter(), middle, 16.0, Icon::Image, palette.text);
        clipped_text(
            ui.painter(),
            at(left + 34.0, top, 80.0, ROW),
            "Solid",
            12.5,
            fonts::REGULAR,
            palette.text,
            egui::Align::Min,
        );
        let wide = 42.0;
        let start = left + WIDTH - 2.0 * INSET - SOLID.len() as f32 * (wide + 3.0);
        let mut wish = None;
        for (index, percent) in SOLID.into_iter().enumerate() {
            let place = at(start + index as f32 * (wide + 3.0), top + 4.0, wide, 26.0);
            let label = format!("{percent} %");
            let response = control(ui, place, ("solid", percent), &label);
            ids.push(response.id);
            let on = state.solid == percent;
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::RadioButton, true, on, format!("Solid {label}"))
            });
            row_background(ui.painter(), place, &response, on, false);
            let color = if on { palette.text } else { palette.muted };
            let font = fonts::font(ui.ctx(), 11.0, fonts::LABEL);
            let center = Align2::CENTER_CENTER;
            ui.painter()
                .text(place.center(), center, label, font, color);
            if response.clicked() {
                wish = Some(Wish::Solid(percent));
            }
        }
        wish
    }
}

fn tiles() -> impl Iterator<Item = (snap::Command, &'static str)> {
    layouts::OPTIONS
        .into_iter()
        .filter(|(command, _)| !matches!(command, snap::Command::Restore | snap::Command::Maximize))
}

/// The rows under the layouts. The last one closes the window.
fn rows(state: State) -> Vec<(String, Icon, Wish)> {
    let size = if state.maximized {
        ("Restore", Icon::Recovery, Op::Restore)
    } else {
        ("Maximize", Icon::Application, Op::Maximize)
    };
    let mark = |on: bool, icon: Icon| if on { Icon::Check } else { icon };
    let mut rows = vec![
        (size.0.to_owned(), size.1, Wish::Window(size.2)),
        (
            "Minimize".to_owned(),
            Icon::ChevronDown,
            Wish::Window(Op::Minimize),
        ),
        (
            "Always on top".to_owned(),
            mark(state.on_top, Icon::Up),
            Wish::OnTop(!state.on_top),
        ),
    ];
    let everywhere = state.workspace.is_none();
    if state.workspaces > 1 {
        for number in (0..state.workspaces).filter(|number| state.workspace != Some(*number)) {
            let label = format!("Move to workspace {}", number + 1);
            rows.push((label, Icon::Forward, Wish::MoveTo(Some(number))));
        }
        if !everywhere {
            let label = "Keep on all workspaces".to_owned();
            rows.push((label, Icon::Grid, Wish::MoveTo(None)));
        }
    }
    if let Some(kept) = state.kept {
        rows.push((KEEP.to_owned(), Icon::Open, Wish::Keep(true)));
        if kept {
            rows.push((FORGET.to_owned(), Icon::Close, Wish::Keep(false)));
        }
    }
    let close = Wish::Window(Op::Close);
    rows.push(("Close".to_owned(), Icon::Close, close));
    rows
}

/// The control that an arrow key goes to.
fn walk(ui: &Ui, ids: &[egui::Id]) -> Option<egui::Id> {
    let step = ui.input_mut(|input| {
        let mut count = |key| input.count_and_consume_key(Modifiers::NONE, key) as isize;
        count(Key::ArrowDown) + count(Key::ArrowRight) - count(Key::ArrowUp) - count(Key::ArrowLeft)
    });
    if step == 0 || ids.is_empty() {
        return None;
    }
    let focused = ui.memory(|memory| memory.focused());
    let now = ids.iter().position(|id| Some(*id) == focused);
    let next = match now {
        Some(now) => now as isize + step,
        None if step > 0 => step - 1,
        None => step,
    };
    Some(ids[next.rem_euclid(ids.len() as isize) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: State = State {
        maximized: false,
        on_top: false,
        solid: 100,
        workspace: Some(0),
        workspaces: 1,
        kept: None,
    };

    fn names(state: State) -> Vec<String> {
        rows(state).into_iter().map(|row| row.0).collect()
    }

    #[test]
    fn the_rows_follow_the_window() {
        assert_eq!(
            names(STATE),
            ["Maximize", "Minimize", "Always on top", "Close"]
        );
        let state = State {
            maximized: true,
            on_top: true,
            workspace: Some(1),
            workspaces: 3,
            ..STATE
        };
        let rows = rows(state);
        assert_eq!(rows[0].0, "Restore");
        assert_eq!(rows[2].2, Wish::OnTop(false));
        assert_eq!(rows[3].2, Wish::MoveTo(Some(0)));
        assert_eq!(rows[4].2, Wish::MoveTo(Some(2)));
        assert_eq!(rows[5].2, Wish::MoveTo(None));
        let mut kept = State {
            kept: Some(false),
            ..STATE
        };
        assert!(!names(kept).iter().any(|name| name == FORGET));
        kept.kept = Some(true);
        assert_eq!(names(kept)[3..], [KEEP, FORGET, "Close"]);
        let everywhere = State {
            workspace: None,
            workspaces: 2,
            ..STATE
        };
        let names = names(everywhere);
        assert!(names.contains(&"Move to workspace 1".to_owned()));
        assert!(!names.contains(&"Keep on all workspaces".to_owned()));
    }

    #[test]
    fn it_stays_on_the_screen() {
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        for from in [pos2(0.0, 0.0), pos2(1279.0, 719.0), pos2(640.0, 20.0)] {
            for short in [false, true] {
                let menu = WindowMenu::new(1, from, short);
                assert!(screen.contains_rect(menu.rect(screen, STATE)));
            }
        }
    }

    #[test]
    fn a_click_and_the_keyboard_choose() {
        let context = egui::Context::default();
        wiz_ui::configure_product_local(&context, wiz_ui::Product::ShellWiz);
        let mut menu = WindowMenu::new(1, Pos2::ZERO, false);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 720.0));
        let area = Rect::from_min_size(Pos2::ZERO, menu.rect(screen, STATE).size());
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(area),
                events,
                ..Default::default()
            };
            let mut wish = None;
            let _ = context.run_ui(input, |ui| {
                ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                    wish = menu.show(ui, STATE);
                });
            });
            wish
        };
        assert_eq!(frame(Vec::new()), None);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let close = area.center_bottom() - vec2(0.0, INSET + ROW / 2.0);
        frame(vec![egui::Event::PointerMoved(close), button(close, true)]);
        let wish = frame(vec![button(close, false)]);
        assert_eq!(wish, Some(Wish::Window(Op::Close)));
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        frame(vec![key(Key::ArrowDown)]);
        frame(Vec::new());
        let wish = frame(vec![key(Key::Enter)]);
        assert_eq!(wish, Some(Wish::Snap(snap::Command::Left)));
        assert_eq!(frame(vec![key(Key::Escape)]), Some(Wish::Dismiss));
    }
}
