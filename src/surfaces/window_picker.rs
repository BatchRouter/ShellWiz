use eframe::egui::{
    self, Align, Key, Modifiers, Rect, Sense, Stroke, Ui, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};
use wiz_ui::{Icon, fonts};

use super::{
    Action, Task, View, at, bar_apps, clipped_text, colors, control, entry_icon, icon_control,
    panel, row_background, task_icon,
};

const WIDTH: f32 = 360.0;
const HEADER: f32 = 55.0;
const ROW: f32 = 43.0;
const ROW_GAP: f32 = 4.0;
const INSET: f32 = 8.0;
const VISIBLE_ROWS: usize = 6;

#[derive(Clone, Copy, PartialEq, Eq)]
struct WindowId {
    handle: isize,
    process: u32,
}

impl From<&Task> for WindowId {
    fn from(task: &Task) -> Self {
        Self {
            handle: task.id,
            process: task.pid,
        }
    }
}

/// A popup anchored to a taskbar application. Each frame uses the current window census.
pub(crate) struct WindowPicker {
    key: String,
    center_x: f32,
    selected: Option<WindowId>,
}

impl WindowPicker {
    pub fn new(key: String, center_x: f32) -> Self {
        Self {
            key,
            center_x,
            selected: None,
        }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub(super) fn follow(&mut self, slot: Rect, strip: Rect) {
        self.center_x = slot.center().x.clamp(strip.left(), strip.right());
    }

    pub fn rect(&self, bar: Rect, bounds: Rect, data: &View<'_>) -> Rect {
        let rows = bar_apps(data)
            .into_iter()
            .find(|app| app.key == self.key)
            .map_or(1, |app| app.windows.len().clamp(1, VISIBLE_ROWS));
        let margin = INSET.min(bounds.width() * 0.25);
        let width = WIDTH.min(bounds.width() - 2.0 * margin);
        let bottom = (bar.top() - INSET).clamp(bounds.top(), bounds.bottom());
        let height = (HEADER + rows as f32 * (ROW + ROW_GAP) + INSET)
            .min((bottom - bounds.top() - INSET).max(0.0));
        let min_left = bounds.left() + margin;
        let max_left = (bounds.right() - margin - width).max(min_left);
        let left = (self.center_x - width * 0.5).clamp(min_left, max_left);
        at(left, bottom - height, width, height)
    }

    pub fn show(&mut self, ui: &mut Ui, data: &View<'_>) -> Option<Action> {
        let Some(app) = bar_apps(data)
            .into_iter()
            .find(|app| app.key == self.key && !app.windows.is_empty())
        else {
            return Some(Action::Dismiss);
        };
        let surface = ui.max_rect();
        let palette = colors();
        let painter = ui.painter();
        panel(painter, surface, 11.0, palette.panel, palette.line);
        let icon_center = pos2(surface.left() + 26.0, surface.top() + 26.0);
        if let Some(entry) = app.pin {
            entry_icon(painter, icon_center, 24.0, entry, data);
        } else {
            task_icon(painter, icon_center, 24.0, app.windows[0], data);
        }
        let close = at(surface.right() - 40.0, surface.top() + 10.0, 29.0, 31.0);
        let header_width = close.left() - surface.left() - 52.0;
        clipped_text(
            painter,
            at(
                surface.left() + 46.0,
                surface.top() + 9.0,
                header_width,
                19.0,
            ),
            app.label(),
            14.0,
            fonts::HEADING,
            palette.text,
            Align::Min,
        );
        let count = app.windows.len();
        let caption = if count == 1 {
            "1 window".to_owned()
        } else {
            format!("{count} windows")
        };
        clipped_text(
            painter,
            at(
                surface.left() + 46.0,
                surface.top() + 29.0,
                header_width,
                14.0,
            ),
            &caption,
            11.0,
            fonts::REGULAR,
            palette.muted,
            Align::Min,
        );
        painter.hline(
            surface.shrink(INSET).x_range(),
            surface.top() + 49.0,
            Stroke::new(1.0_f32, palette.line),
        );
        if icon_control(
            ui,
            close,
            "close_window_picker",
            "Close window picker",
            Icon::Close,
            palette.muted,
        )
        .clicked()
        {
            return Some(Action::Dismiss);
        }

        let body = Rect::from_min_max(
            surface.left_top() + vec2(INSET, HEADER),
            surface.right_bottom() - Vec2::splat(INSET),
        );
        if body.height() <= 0.0 {
            return None;
        }
        let list = ui.interact(
            body,
            ui.make_persistent_id(("window_picker_list", &self.key)),
            Sense::focusable_noninteractive(),
        );
        list.widget_info(|| WidgetInfo::labeled(WidgetType::Panel, true, "Open windows"));
        let step = ui.input_mut(|input| {
            let down = input.count_and_consume_key(Modifiers::NONE, Key::ArrowDown);
            let up = input.count_and_consume_key(Modifiers::NONE, Key::ArrowUp);
            down as isize - up as isize
        });
        let previous = self.selected;
        let index = self.select(&app.windows, data.active, step);
        let selected = WindowId::from(app.windows[index]);
        let scroll_to_selection = previous != Some(selected) || step != 0;
        let list_focused = ui.memory_mut(|memory| {
            if scroll_to_selection && !memory.has_focus(list.id) {
                memory.request_focus(list.id);
            }
            if step != 0 {
                // egui resolves arrow-key focus after widget drawing unless this
                // picker handles the movement first.
                memory.move_focus(egui::FocusDirection::None);
            }
            memory.set_focus_lock_filter(
                list.id,
                egui::EventFilter {
                    vertical_arrows: true,
                    ..egui::EventFilter::default()
                },
            );
            memory.has_focus(list.id)
        });
        let launch =
            list_focused && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        if launch && (previous == Some(selected) || step != 0) {
            return Some(Action::Task(selected.handle));
        }

        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(body));
            ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            egui::ScrollArea::vertical()
                .id_salt(("window_picker_rows", &self.key))
                .animated(false)
                .max_height(body.height())
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let width = (ui.available_width() - 7.0).max(0.0);
                    let mut action = None;
                    for task in app.windows {
                        let (slot, _) =
                            ui.allocate_exact_size(vec2(width, ROW + ROW_GAP), Sense::hover());
                        let rect = Rect::from_min_size(slot.min, vec2(width, ROW));
                        let is_selected = WindowId::from(task) == selected;
                        if is_selected && scroll_to_selection {
                            ui.scroll_to_rect(rect, None);
                        }
                        if ui.is_rect_visible(rect) {
                            let response =
                                window_row(ui, rect, task, data, is_selected && list_focused);
                            if response.has_focus() {
                                self.selected = Some(WindowId::from(task));
                            }
                            if response.clicked() {
                                action = Some(Action::Task(task.id));
                            }
                        }
                    }
                    action
                })
                .inner
        })
        .inner
    }

    fn select(&mut self, windows: &[&Task], active: isize, step: isize) -> usize {
        let current = windows
            .iter()
            .position(|task| Some(WindowId::from(*task)) == self.selected);
        let fallback = || {
            windows
                .iter()
                .position(|task| task.id == active && !task.minimized)
                .or_else(|| windows.iter().position(|task| !task.minimized))
                .unwrap_or(0)
        };
        let index = (current.unwrap_or_else(fallback) as isize + step)
            .rem_euclid(windows.len() as isize) as usize;
        self.selected = Some(WindowId::from(windows[index]));
        index
    }
}

fn window_row(ui: &Ui, rect: Rect, task: &Task, data: &View<'_>, selected: bool) -> egui::Response {
    let active = task.id == data.active && !task.minimized;
    let state = if task.minimized {
        "Minimized"
    } else if active {
        "Active"
    } else {
        ""
    };
    let title = if task.title.is_empty() {
        &task.app
    } else {
        &task.title
    };
    let label = if state.is_empty() {
        title.to_owned()
    } else {
        format!("{title}, {state}")
    };
    let response = control(ui, rect, ("picker_window", task.id, task.pid), &label);
    let painter = ui.painter();
    let palette = colors();
    row_background(painter, rect, &response, selected, active);
    task_icon(
        painter,
        rect.left_center() + vec2(21.0, 0.0),
        22.0,
        task,
        data,
    );
    let title_width = rect.width() - 54.0;
    let (top, height) = if state.is_empty() {
        (rect.top(), rect.height())
    } else {
        (rect.top() + 4.0, 19.0)
    };
    clipped_text(
        painter,
        at(rect.left() + 42.0, top, title_width, height),
        title,
        13.0,
        fonts::LABEL,
        palette.text,
        Align::Min,
    );
    if !state.is_empty() {
        clipped_text(
            painter,
            at(rect.left() + 42.0, rect.top() + 24.0, title_width, 14.0),
            state,
            10.5,
            fonts::REGULAR,
            if active {
                palette.accent
            } else {
                palette.muted
            },
            Align::Min,
        );
    }
    response.on_hover_text(label)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Appearance, Panel};
    use eframe::egui::{Context, Event, FullOutput, PointerButton, Pos2, RawInput};
    use std::collections::HashMap;

    fn task(id: isize) -> Task {
        Task {
            id,
            pid: 1,
            title: format!("Editor document {id}"),
            app: "Editor".into(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: false,
        }
    }

    fn with_view<T>(tasks: &[Task], active: isize, run: impl FnOnce(View<'_>) -> T) -> T {
        run(View {
            appearance: Appearance::default(),
            apps: &[],
            places: &[],
            pins: &[],
            taskbar_pins: None,
            files: &[],
            tasks,
            active,
            icons: &HashMap::new(),
            app_icons: &HashMap::new(),
            shortcut_ids: &HashMap::new(),
            hotkey: "",
            clock: "",
            date: "",
            panel: Panel::Windows,
            session: false,
            shared: true,
            status: None,
            searching: false,
            file_search: false,
        })
    }

    fn context() -> Context {
        let ctx = Context::default();
        wiz_ui::configure_product_local(&ctx, wiz_ui::Product::ShellWiz);
        ctx.enable_accesskit();
        ctx
    }

    fn frame(
        ctx: &Context,
        picker: &mut WindowPicker,
        tasks: &[Task],
        active: isize,
        events: impl IntoIterator<Item = Event>,
    ) -> (Option<Action>, FullOutput) {
        let bounds = at(0.0, 0.0, 440.0, 490.0);
        let bar = at(0.0, 442.0, 440.0, 48.0);
        with_view(tasks, active, |view| {
            let rect = picker.rect(bar, bounds, &view);
            let mut action = None;
            let output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(bounds),
                    events: events.into_iter().collect(),
                    ..RawInput::default()
                },
                |ui| {
                    let mut pane = crate::region(ui, rect, "test_window_picker");
                    action = picker.show(&mut pane, &view).or_else(|| action.take());
                },
            );
            (action, output)
        })
    }

    fn key(key: Key) -> [Event; 2] {
        [true, false].map(|pressed| Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        })
    }

    fn button_center(output: &FullOutput, label: &str) -> Option<Pos2> {
        let bounds = output
            .platform_output
            .accesskit_update
            .as_ref()?
            .nodes
            .iter()
            .find_map(|(_, node)| {
                (node.label() == Some(label))
                    .then(|| node.bounds())
                    .flatten()
            })?;
        Some(pos2(
            ((bounds.x0 + bounds.x1) * 0.5) as f32,
            ((bounds.y0 + bounds.y1) * 0.5) as f32,
        ))
    }

    #[test]
    fn group_click_opens_a_picker_and_ctrl_click_still_cycles() {
        let tasks = [task(1), task(2)];
        with_view(&tasks, 1, |view| {
            let groups = bar_apps(&view);
            assert!(
                matches!(groups[0].click_action(1, 150.0, false), Some(Action::WindowGroup(key, x)) if key == "editor" && x == 150.0)
            );
            assert!(matches!(
                groups[0].click_action(1, 150.0, true),
                Some(Action::Task(2))
            ));
        });
        with_view(&tasks[..1], 1, |view| {
            assert!(matches!(
                bar_apps(&view)[0].click_action(1, 150.0, false),
                Some(Action::Task(1))
            ));
        });
    }

    #[test]
    fn picker_is_anchored_and_stays_within_narrow_or_short_bounds() {
        let tasks: Vec<_> = (1..=12).map(task).collect();
        with_view(&tasks, 1, |view| {
            let wide = at(20.0, 0.0, 740.0, 400.0);
            let bar = at(20.0, 352.0, 740.0, 48.0);
            let rect = WindowPicker::new("editor".into(), 382.0).rect(bar, wide, &view);
            assert_eq!(rect.center().x, 382.0);
            assert_eq!(rect.bottom(), bar.top() - INSET);
            assert!(rect.height() <= HEADER + VISIBLE_ROWS as f32 * (ROW + ROW_GAP) + INSET);

            let narrow = at(20.0, 50.0, 216.0, 198.0);
            let bar = at(20.0, 200.0, 216.0, 48.0);
            for x in [20.0, 236.0] {
                let rect = WindowPicker::new("editor".into(), x).rect(bar, narrow, &view);
                assert!(narrow.contains_rect(rect));
                assert!(rect.bottom() < bar.top());
            }
        });
    }

    #[test]
    fn arrow_wrap_scrolls_the_selected_window_into_view_and_enter_selects_it() {
        let ctx = context();
        let tasks: Vec<_> = (1..=12).map(task).collect();
        let mut picker = WindowPicker::new("editor".into(), 210.0);
        let (_, output) = frame(&ctx, &mut picker, &tasks, 1, []);
        assert!(button_center(&output, "Editor document 1, Active").is_some());
        assert!(button_center(&output, "Editor document 12").is_none());
        assert!(
            frame(&ctx, &mut picker, &tasks, 1, key(Key::ArrowUp))
                .0
                .is_none()
        );
        let (_, output) = frame(&ctx, &mut picker, &tasks, 1, []);
        assert!(button_center(&output, "Editor document 12").is_some());
        assert!(matches!(
            frame(&ctx, &mut picker, &tasks, 1, key(Key::Enter)).0,
            Some(Action::Task(12))
        ));
        assert!(
            frame(&ctx, &mut picker, &tasks, 1, key(Key::ArrowDown))
                .0
                .is_none()
        );
        assert!(matches!(
            frame(&ctx, &mut picker, &tasks, 1, key(Key::Enter)).0,
            Some(Action::Task(1))
        ));
    }

    #[test]
    fn click_uses_the_minimized_windows_full_title_and_action() {
        let ctx = context();
        let mut minimized = task(2);
        minimized.minimized = true;
        minimized.title =
            "A long document name requiring truncation in the window chooser".repeat(3);
        let label = format!("{}, Minimized", minimized.title);
        let tasks = [task(1), minimized];
        let mut picker = WindowPicker::new("editor".into(), 210.0);
        let (_, output) = frame(&ctx, &mut picker, &tasks, 1, []);
        let point =
            button_center(&output, &label).expect("label includes the full title and state");
        frame(&ctx, &mut picker, &tasks, 1, [Event::PointerMoved(point)]);
        let click = |pressed| Event::PointerButton {
            pos: point,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        assert!(
            frame(&ctx, &mut picker, &tasks, 1, [click(true)])
                .0
                .is_none()
        );
        assert!(matches!(
            frame(&ctx, &mut picker, &tasks, 1, [click(false)]).0,
            Some(Action::Task(2))
        ));
    }

    #[test]
    fn selection_survives_reorder_but_enter_ignores_a_recycled_handle() {
        let ctx = context();
        let mut picker = WindowPicker::new("editor".into(), 210.0);
        let tasks = [task(1), task(2)];
        frame(&ctx, &mut picker, &tasks, 2, []);
        let reordered = [task(2), task(1)];
        assert!(matches!(
            frame(&ctx, &mut picker, &reordered, 1, key(Key::Enter)).0,
            Some(Action::Task(2))
        ));
        let recycled = [Task { pid: 2, ..task(2) }, task(1)];
        assert!(
            frame(&ctx, &mut picker, &recycled, 1, key(Key::Enter))
                .0
                .is_none()
        );
        assert!(matches!(
            frame(&ctx, &mut picker, &recycled, 1, key(Key::Enter)).0,
            Some(Action::Task(1))
        ));
        assert!(matches!(
            frame(&ctx, &mut picker, &[], 0, []).0,
            Some(Action::Dismiss)
        ));
    }
}
