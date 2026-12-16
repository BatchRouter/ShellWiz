use std::collections::HashMap;

use eframe::egui::{
    self, Align, Color32, Key, Modifiers, Rect, Response, Sense, Stroke, Ui, Vec2, WidgetInfo,
    WidgetType, vec2,
};
use wiz_ui::{CONTROL_HEIGHT, Icon, fonts};

use crate::{
    catalog::{Entry, Kind},
    tasks::{
        ops::{self, Op, PendingEnd},
        relaunch_entry,
    },
};

use super::{
    Action, BarApp, Task, View, app_key, at, bar_apps, clipped_text, colors, entry_icon, icon,
    panel, row_background, task_icon,
};

const WIDTH: f32 = 320.0;
const HEADER: f32 = 52.0;
const INSET: f32 = 7.0;
const DIVIDER: f32 = 7.0;
const MAX_BODY_HEIGHT: f32 = 355.0;
const DANGER: Color32 = Color32::from_rgb(255, 174, 160);

type WindowId = (isize, u32);

fn window_id(task: &Task) -> WindowId {
    (task.id, task.pid)
}

fn window_title(task: &Task) -> &str {
    if task.title.is_empty() {
        &task.app
    } else {
        &task.title
    }
}

pub(crate) struct AppMenu {
    key: String,
    center_x: f32,
    preview: Option<WindowId>,
    opened_windows: Option<Vec<WindowId>>,
    selected: Option<WindowId>,
    chooser: Option<Chooser>,
    confirmation: Option<Confirmation>,
    error: Option<String>,
    executable: HashMap<WindowId, Option<Entry>>,
    focus: Option<Command>,
    last_focused: Option<Command>,
}

struct Confirmation {
    target: WindowId,
    name: String,
    title: String,
    pending: PendingEnd,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Chooser {
    Window,
    End,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Command {
    Choose,
    ChooseWindow(WindowId),
    Back,
    Switch,
    Minimize,
    Maximize,
    Restore,
    NewWindow,
    OpenLocation,
    Pin,
    Close,
    CloseGroup,
    End,
    CancelEnd,
    ConfirmEnd,
}

struct Row {
    command: Command,
    label: String,
    icon: Icon,
    enabled: bool,
    divider: bool,
}

impl Row {
    fn new(command: Command, label: impl Into<String>, icon: Icon, enabled: bool) -> Self {
        Self {
            command,
            label: label.into(),
            icon,
            enabled,
            divider: false,
        }
    }

    fn section(mut self) -> Self {
        self.divider = true;
        self
    }
}

impl AppMenu {
    pub fn new(key: String, center_x: f32, target: Option<WindowId>) -> Self {
        Self {
            key,
            center_x,
            preview: target,
            opened_windows: None,
            selected: target,
            chooser: None,
            confirmation: None,
            error: None,
            executable: HashMap::new(),
            focus: Some(Command::Switch),
            last_focused: None,
        }
    }

    pub fn rect(&self, bar: Rect, bounds: Rect, data: &View<'_>) -> Rect {
        let groups = bar_apps(data);
        let group = groups.iter().find(|app| app.key == self.key);
        let running = group.map_or(0, |app| app.windows.len());
        let original = self.opened_windows.as_ref().map_or_else(
            || if self.preview.is_some() { 1 } else { running },
            Vec::len,
        );
        let body = if self.confirmation.is_some() {
            194.0
        } else if self.chooser.is_some() {
            let live = group.map_or(0, |app| self.live_windows(&app.windows).len());
            (live + 1) as f32 * CONTROL_HEIGHT
        } else {
            let selected = self.selected.or_else(|| {
                (self.opened_windows.is_none() && original == 1)
                    .then(|| group?.windows.first().map(|task| window_id(task)))
                    .flatten()
            });
            let first = selected.or_else(|| self.opened_windows.as_ref()?.first().copied());
            let executable =
                |target: WindowId| self.executable.get(&target).is_none_or(Option::is_some);
            let has_entry = group.and_then(|app| catalog_entry(app, data)).is_some()
                || first.is_some_and(executable)
                || (self.opened_windows.is_none() && original > 0);
            let has_location = selected.is_some_and(executable);
            let rows = (if original > 1 {
                7
            } else if original == 1 {
                5
            } else {
                0
            }) + usize::from(has_entry) * 2
                + usize::from(has_location);
            let dividers = usize::from(original > 0) * (1 + usize::from(has_entry || has_location));
            let message = if self.error.is_some() { 65.0 } else { 0.0 };
            rows as f32 * CONTROL_HEIGHT + dividers as f32 * DIVIDER + message
        }
        .min(MAX_BODY_HEIGHT);
        let margin = INSET.min(bounds.width() * 0.25);
        let width = WIDTH.min(bounds.width() - 2.0 * margin);
        let bottom = (bar.top() - INSET).clamp(bounds.top(), bounds.bottom());
        let height = (HEADER + body + INSET).min((bottom - bounds.top() - INSET).max(0.0));
        let min_left = bounds.left() + margin;
        let max_left = (bounds.right() - margin - width).max(min_left);
        let left = (self.center_x - width * 0.5).clamp(min_left, max_left);
        at(left, bottom - height, width, height)
    }

    pub fn show(&mut self, ui: &mut Ui, data: &View<'_>) -> Option<Action> {
        let Some(app) = bar_apps(data).into_iter().find(|app| app.key == self.key) else {
            return Some(Action::Dismiss);
        };
        self.capture(&app.windows);
        let windows = self.live_windows(&app.windows);
        let selected = windows
            .iter()
            .copied()
            .find(|task| self.selected == Some(window_id(task)));
        let is_group = self
            .opened_windows
            .as_ref()
            .is_some_and(|windows| windows.len() > 1);
        let entry_task = if self.selected.is_some() {
            selected
        } else {
            let first = self
                .opened_windows
                .as_ref()
                .and_then(|windows| windows.first());
            windows
                .iter()
                .copied()
                .find(|task| first == Some(&window_id(task)))
        };
        let executable = entry_task.and_then(|task| {
            self.executable
                .entry(window_id(task))
                .or_insert_with(|| {
                    if task.title == crate::settings::TITLE && task.app == "ShellWiz Settings" {
                        None
                    } else {
                        relaunch_entry(task)
                    }
                })
                .clone()
        });
        let location = selected.and(executable.as_ref()).and_then(file_location);
        let entry = catalog_entry(&app, data).cloned().or(executable);

        let surface = ui.max_rect();
        let painter = ui.painter();
        let palette = colors();
        panel(painter, surface, 11.0, palette.panel, palette.line);
        let center = surface.left_top() + vec2(24.0, HEADER * 0.5);
        if self.confirmation.is_some() {
            icon(painter, center, 21.0, Icon::Warning, DANGER);
        } else if let Some(task) = selected.or_else(|| windows.first().copied()) {
            task_icon(painter, center, 23.0, task, data);
        } else if let Some(pin) = app.pin {
            entry_icon(painter, center, 23.0, pin, data);
        }
        let (heading, caption) = if let Some(confirmation) = &self.confirmation {
            ("End task?", confirmation.name.clone())
        } else if let Some(chooser) = self.chooser {
            let caption = if chooser == Chooser::End {
                "End task"
            } else {
                app.label()
            };
            ("Choose a window", caption.to_owned())
        } else if let Some(task) = selected {
            (app.label(), window_title(task).to_owned())
        } else if self.selected.is_some() {
            (app.label(), "Window no longer available".to_owned())
        } else if is_group {
            (app.label(), format!("{} open windows", windows.len()))
        } else {
            (app.label(), "Pinned to taskbar".to_owned())
        };
        for (value, y, height, size, weight, tint) in [
            (heading, 8.0, 20.0, 14.0, fonts::HEADING, palette.text),
            (&caption, 28.0, 15.0, 11.0, fonts::REGULAR, palette.muted),
        ] {
            clipped_text(
                painter,
                at(
                    surface.left() + 42.0,
                    surface.top() + y,
                    surface.width() - 52.0,
                    height,
                ),
                value,
                size,
                weight,
                tint,
                Align::Min,
            );
        }
        painter.hline(
            surface.shrink(INSET).x_range(),
            surface.top() + HEADER - 3.0,
            Stroke::new(1.0_f32, palette.line),
        );

        let live_group: Vec<WindowId> = windows.iter().map(|task| window_id(task)).collect();
        let (rows, notice) = if let Some(confirmation) = &self.confirmation {
            let available = live_group.contains(&confirmation.target);
            let scope = if available {
                format!(
                    "Process ID {}\n\nThis forces the entire process to close, including any other windows it owns. Unsaved work may be lost.\n\n{}",
                    confirmation.target.1,
                    confirmation.title.chars().take(100).collect::<String>(),
                )
            } else {
                format!(
                    "The selected window (PID {}) is no longer available.",
                    confirmation.target.1
                )
            };
            (
                vec![
                    Row::new(Command::CancelEnd, "Cancel", Icon::Back, true),
                    Row::new(Command::ConfirmEnd, "End task", Icon::Stop, available),
                ],
                Some(scope),
            )
        } else if self.chooser.is_some() {
            let mut rows = vec![Row::new(Command::Back, "Back", Icon::Back, true)];
            rows.extend(windows.iter().map(|task| {
                let state = if task.minimized {
                    " · Minimized"
                } else if task.id == data.active {
                    " · Active"
                } else {
                    ""
                };
                let label = format!("{} · PID {}{state}", window_title(task), task.pid);
                let glyph = if self.selected == Some(window_id(task)) {
                    Icon::Check
                } else {
                    Icon::Application
                };
                Row::new(Command::ChooseWindow(window_id(task)), label, glyph, true)
            }));
            (rows, None)
        } else {
            (
                menu_rows(
                    is_group,
                    live_group.len(),
                    selected,
                    self.opened_windows
                        .as_ref()
                        .is_some_and(|windows| !windows.is_empty()),
                    entry.is_some(),
                    app.pin.is_some(),
                    location.is_some(),
                ),
                self.error.clone(),
            )
        };

        let body = Rect::from_min_max(
            surface.left_top() + vec2(INSET, HEADER),
            surface.right_bottom() - Vec2::splat(INSET),
        );
        let command = (body.height() > 0.0)
            .then(|| self.draw_rows(ui, body, &rows, notice.as_deref()))
            .flatten()?;
        ui.ctx().request_repaint();
        self.run_command(command, selected, &windows, entry, location)
    }

    fn capture(&mut self, windows: &[&Task]) {
        if self.opened_windows.is_some() {
            return;
        }
        let opened: Vec<_> = if let Some(target) = self.preview {
            vec![target]
        } else {
            windows.iter().map(|task| window_id(task)).collect()
        };
        match opened.as_slice() {
            [] => self.focus = Some(Command::NewWindow),
            [window] => self.selected = Some(*window),
            _ => self.focus = Some(Command::Choose),
        }
        self.opened_windows = Some(opened);
    }

    fn live_windows<'a>(&self, windows: &[&'a Task]) -> Vec<&'a Task> {
        // Keep the original order and never replace a missing identity with another window.
        self.opened_windows
            .iter()
            .flatten()
            .filter_map(|id| windows.iter().copied().find(|task| window_id(task) == *id))
            .collect()
    }

    fn draw_rows(
        &mut self,
        ui: &mut Ui,
        body: Rect,
        rows: &[Row],
        notice: Option<&str>,
    ) -> Option<Command> {
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(body));
            ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            egui::ScrollArea::vertical()
                .id_salt(("app_menu_rows", self.chooser, self.confirmation.is_some()))
                .max_height(body.height())
                .animated(false)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let width = (ui.available_width() - 5.0).max(0.0);
                    if let Some(notice) = notice {
                        let tint = if self.confirmation.is_some() {
                            colors().text
                        } else {
                            DANGER
                        };
                        ui.scope(|ui| {
                            ui.set_width(width);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(notice)
                                        .font(fonts::font(ui.ctx(), 12.0, fonts::REGULAR))
                                        .color(tint),
                                )
                                .wrap(),
                            );
                            ui.add_space(INSET);
                        });
                    }
                    let keyboard = self.navigate(ui, rows);
                    let focused = rows.iter().find_map(|row| {
                        (row.enabled
                            && ui.memory(|memory| {
                                memory.has_focus(ui.make_persistent_id(row.command))
                            }))
                        .then_some(row.command)
                    });
                    let scroll_to_focus = focused != self.last_focused
                        && (self.confirmation.is_none() || focused != Some(Command::CancelEnd));
                    self.last_focused = focused;
                    let mut clicked = None;
                    for row in rows {
                        if row.divider {
                            let (line, _) =
                                ui.allocate_exact_size(vec2(width, DIVIDER), Sense::hover());
                            ui.painter().hline(
                                line.shrink2(vec2(4.0, 0.0)).x_range(),
                                line.center().y,
                                Stroke::new(1.0_f32, colors().line),
                            );
                        }
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(width, CONTROL_HEIGHT), Sense::hover());
                        let response = draw_row(ui, rect, row);
                        if scroll_to_focus && focused == Some(row.command) {
                            ui.scroll_to_rect(rect, None);
                        }
                        if row.enabled && response.clicked() {
                            clicked = Some(row.command);
                        }
                    }
                    clicked.or(keyboard)
                })
                .inner
        })
        .inner
    }

    fn navigate(&mut self, ui: &Ui, rows: &[Row]) -> Option<Command> {
        let enabled: Vec<_> = rows
            .iter()
            .filter(|row| row.enabled)
            .map(|row| row.command)
            .collect();
        let (move_by, home, end, activate) = ui.input_mut(|input| {
            let down = input.count_and_consume_key(Modifiers::NONE, Key::ArrowDown) as isize;
            let up = input.count_and_consume_key(Modifiers::NONE, Key::ArrowUp) as isize;
            let mut activate = false;
            input.events.retain(|event| {
                if let egui::Event::Key {
                    key: Key::Enter | Key::Space,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = event
                {
                    activate |= !repeat && *modifiers == Modifiers::NONE;
                    false
                } else {
                    true
                }
            });
            (
                down - up,
                input.consume_key(Modifiers::NONE, Key::Home),
                input.consume_key(Modifiers::NONE, Key::End),
                activate,
            )
        });
        let requested = self
            .focus
            .take()
            .filter(|command| enabled.contains(command));
        if enabled.is_empty() {
            return None;
        }
        ui.memory_mut(|memory| {
            let focused = enabled
                .iter()
                .position(|command| memory.has_focus(ui.make_persistent_id(*command)));
            let chosen = if home {
                enabled.first().copied()
            } else if end {
                enabled.last().copied()
            } else if move_by != 0 {
                let start =
                    focused.map_or(if move_by > 0 { -1 } else { 0 }, |index| index as isize);
                Some(enabled[(start + move_by).rem_euclid(enabled.len() as isize) as usize])
            } else {
                requested.or_else(|| focused.map(|index| enabled[index]))
            };
            if let Some(command) = chosen {
                let id = ui.make_persistent_id(command);
                memory.request_focus(id);
                memory.set_focus_lock_filter(
                    id,
                    egui::EventFilter {
                        vertical_arrows: true,
                        ..Default::default()
                    },
                );
            }
            if move_by != 0 {
                memory.move_focus(egui::FocusDirection::None);
            }
            if activate && requested.is_none() && focused.map(|index| enabled[index]) == chosen {
                return chosen;
            }
            None
        })
    }

    fn run_command(
        &mut self,
        command: Command,
        selected: Option<&Task>,
        live_windows: &[&Task],
        entry: Option<Entry>,
        location: Option<Entry>,
    ) -> Option<Action> {
        self.error = None;
        match command {
            Command::Choose => {
                self.chooser = Some(Chooser::Window);
                self.focus = Some(Command::Back);
            }
            Command::Back => {
                self.chooser = None;
                self.focus = Some(Command::Choose);
            }
            Command::ChooseWindow(target) => {
                if let Some(task) = live_windows
                    .iter()
                    .copied()
                    .find(|task| window_id(task) == target)
                {
                    self.selected = Some(target);
                    self.focus = Some(Command::Switch);
                    if self.chooser.take() == Some(Chooser::End) {
                        self.prepare_end(task);
                    }
                }
            }
            Command::NewWindow => return entry.map(Action::Launch),
            Command::OpenLocation => return location.map(Action::Launch),
            Command::Pin => return entry.map(Action::Pin),
            Command::CloseGroup if live_windows.len() > 1 && self.preview.is_none() => {
                return Some(Action::CloseGroup(
                    live_windows.iter().map(|task| window_id(task)).collect(),
                ));
            }
            Command::End => {
                if let Some(task) = selected {
                    self.prepare_end(task);
                } else if self.preview.is_none() && !live_windows.is_empty() {
                    self.chooser = Some(Chooser::End);
                    self.focus = Some(Command::Back);
                }
            }
            Command::CancelEnd => {
                self.confirmation = None;
                self.focus = Some(Command::Switch);
            }
            Command::ConfirmEnd => {
                if let Some(confirmation) = self.confirmation.take() {
                    if live_windows
                        .iter()
                        .any(|task| window_id(task) == confirmation.target)
                    {
                        match confirmation.pending.finish() {
                            Ok(()) => return Some(Action::Dismiss),
                            Err(error) => self.error = Some(error),
                        }
                    }
                    self.focus = Some(Command::Switch);
                }
            }
            _ => {
                let op = match command {
                    Command::Switch => Op::Activate,
                    Command::Minimize => Op::Minimize,
                    Command::Maximize => Op::Maximize,
                    Command::Restore => Op::Restore,
                    Command::Close => Op::Close,
                    _ => return None,
                };
                return selected.map(|task| Action::WindowOp(op, task.id, task.pid));
            }
        }
        None
    }

    fn prepare_end(&mut self, task: &Task) {
        match ops::prepare_end(task) {
            Ok(pending) => {
                self.confirmation = Some(Confirmation {
                    pending,
                    target: window_id(task),
                    name: task.app.clone(),
                    title: window_title(task).to_owned(),
                });
                self.focus = Some(Command::CancelEnd);
            }
            Err(error) => self.error = Some(error),
        }
    }
}

fn catalog_entry<'a>(app: &BarApp<'a>, data: &View<'a>) -> Option<&'a Entry> {
    app.pin
        .or_else(|| {
            data.apps
                .iter()
                .filter(|entry| entry.kind == Kind::App)
                .find(|entry| app_key(&entry.label) == app.key)
        })
        .or_else(|| {
            data.apps
                .iter()
                .filter(|entry| entry.kind == Kind::App)
                .find(|entry| {
                    entry
                        .path
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .is_some_and(|stem| app_key(stem) == app.key)
                })
        })
}

fn file_location(entry: &Entry) -> Option<Entry> {
    let path = entry.path.parent()?.to_owned();
    if !path.is_absolute() {
        return None;
    }
    Some(Entry {
        label: "Open file location".into(),
        path,
        kind: Kind::Folder,
    })
}

fn menu_rows(
    group: bool,
    live_count: usize,
    selected: Option<&Task>,
    window_commands: bool,
    has_entry: bool,
    pinned: bool,
    has_location: bool,
) -> Vec<Row> {
    let mut rows = Vec::new();
    if group {
        let label = selected.map_or("Choose a window", window_title);
        rows.push(Row::new(Command::Choose, label, Icon::List, live_count > 0));
    }
    if window_commands {
        rows.push(Row::new(
            Command::Switch,
            "Switch to",
            Icon::Open,
            selected.is_some(),
        ));
        rows.push(Row::new(
            Command::Minimize,
            "Minimize",
            Icon::ChevronDown,
            selected.is_some_and(|task| !task.minimized),
        ));
        if selected.is_some_and(|task| task.minimized || ops::maximized(task)) {
            rows.push(Row::new(Command::Restore, "Restore", Icon::Recovery, true));
        } else {
            rows.push(Row::new(
                Command::Maximize,
                "Maximize",
                Icon::Application,
                selected.is_some(),
            ));
        }
    }
    if has_entry {
        let new_window = if window_commands {
            "New window"
        } else {
            "Open"
        };
        let launch = Row::new(Command::NewWindow, new_window, Icon::Plus, true);
        rows.push(if window_commands {
            launch.section()
        } else {
            launch
        });
        let (label, glyph) = if pinned {
            ("Unpin from taskbar", Icon::Lock)
        } else {
            ("Pin to taskbar", Icon::Add)
        };
        rows.push(Row::new(Command::Pin, label, glyph, true));
    }
    if has_location {
        let row = Row::new(
            Command::OpenLocation,
            "Open file location",
            Icon::Folder,
            true,
        );
        rows.push(if has_entry { row } else { row.section() });
    }
    if window_commands {
        rows.push(
            Row::new(
                Command::Close,
                "Close window",
                Icon::Close,
                selected.is_some(),
            )
            .section(),
        );
        if group {
            rows.push(Row::new(
                Command::CloseGroup,
                "Close all windows",
                Icon::Close,
                live_count > 1,
            ));
        }
        rows.push(Row::new(
            Command::End,
            "End task",
            Icon::Stop,
            selected.is_some() || (group && live_count > 0),
        ));
    }
    rows
}

fn draw_row(ui: &Ui, rect: Rect, row: &Row) -> Response {
    let sense = if row.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.make_persistent_id(row.command), sense);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, row.enabled, &row.label));
    let painter = ui.painter();
    if row.enabled {
        row_background(painter, rect, &response, false, false);
    }
    let palette = colors();
    let tint = if !row.enabled {
        palette.muted.gamma_multiply(0.65)
    } else if matches!(row.command, Command::End | Command::ConfirmEnd) {
        DANGER
    } else {
        palette.text
    };
    icon(
        painter,
        rect.left_center() + vec2(16.0, 0.0),
        16.0,
        row.icon,
        tint,
    );
    let tail = if row.command == Command::Choose {
        icon(
            painter,
            rect.right_center() - vec2(14.0, 0.0),
            14.0,
            Icon::ChevronRight,
            tint,
        );
        27.0
    } else {
        9.0
    };
    let label = at(
        rect.left() + 32.0,
        rect.top(),
        rect.width() - 32.0 - tail,
        rect.height(),
    );
    clipped_text(
        painter,
        label,
        &row.label,
        12.5,
        fonts::REGULAR,
        tint,
        Align::Min,
    );
    if matches!(row.command, Command::Choose | Command::ChooseWindow(_)) {
        response.on_hover_text(&row.label)
    } else {
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Appearance, Panel};
    use eframe::egui::{Context, Event, RawInput};

    fn task(id: isize, pid: u32) -> Task {
        Task {
            id,
            pid,
            title: format!("Editor document {id}"),
            app: "Editor".into(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: true,
        }
    }

    fn context() -> Context {
        let ctx = Context::default();
        wiz_ui::configure_product_local(&ctx, wiz_ui::Product::ShellWiz);
        ctx
    }

    fn frame(
        ctx: &Context,
        menu: &mut AppMenu,
        tasks: &[Task],
        key: Option<Key>,
    ) -> Option<Action> {
        let bounds = at(0.0, 0.0, 440.0, 490.0);
        let bar = at(0.0, 442.0, 440.0, 48.0);
        let icons = HashMap::new();
        let app_icons = HashMap::new();
        let view = View {
            appearance: Appearance::default(),
            apps: &[],
            places: &[],
            pins: &[],
            taskbar_pins: None,
            files: &[],
            tasks,
            active: 0,
            icons: &icons,
            app_icons: &app_icons,
            shortcut_ids: &HashMap::new(),
            hotkey: "",
            clock: "",
            date: "",
            panel: Panel::TaskMenu,
            session: false,
            shared: true,
            status: None,
            searching: false,
            file_search: false,
        };
        // Keep the headless test independent of the desktop window census.
        for task in tasks {
            menu.executable.insert(window_id(task), None);
        }
        let rect = menu.rect(bar, bounds, &view);
        let mut action = None;
        let _ = ctx.run_ui(
            RawInput {
                screen_rect: Some(bounds),
                events: key
                    .into_iter()
                    .flat_map(|key| {
                        [true, false].map(|pressed| Event::Key {
                            key,
                            physical_key: None,
                            pressed,
                            repeat: false,
                            modifiers: Modifiers::NONE,
                        })
                    })
                    .collect(),
                ..RawInput::default()
            },
            |ui| {
                let mut pane = crate::region(ui, rect, "test_app_menu");
                action = menu.show(&mut pane, &view).or_else(|| action.take());
            },
        );
        action
    }

    #[test]
    fn keyboard_selects_the_exact_group_window_and_focuses_switch() {
        let ctx = context();
        let tasks = [task(1, 21), task(2, 22)];
        let mut menu = AppMenu::new("editor".into(), 210.0, None);
        assert!(frame(&ctx, &mut menu, &tasks, None).is_none());
        assert!(frame(&ctx, &mut menu, &tasks, Some(Key::Enter)).is_none());
        assert!(menu.chooser == Some(Chooser::Window));
        assert!(frame(&ctx, &mut menu, &tasks, None).is_none());
        assert!(frame(&ctx, &mut menu, &tasks, Some(Key::End)).is_none());
        assert!(frame(&ctx, &mut menu, &tasks, Some(Key::Enter)).is_none());
        assert_eq!(menu.selected, Some((2, 22)));
        let reordered = [tasks[1].clone(), tasks[0].clone()];
        assert!(frame(&ctx, &mut menu, &reordered, None).is_none());
        assert!(matches!(
            frame(&ctx, &mut menu, &reordered, Some(Key::Enter)),
            Some(Action::WindowOp(Op::Activate, 2, 22))
        ));
        let recycled = [task(2, 77), tasks[0].clone()];
        assert!(frame(&ctx, &mut menu, &recycled, Some(Key::Enter)).is_none());
        assert_eq!(menu.selected, Some((2, 22)));
    }

    #[test]
    fn end_task_without_a_group_selection_opens_a_chooser() {
        let ctx = context();
        let tasks = [task(1, 21), task(2, 22)];
        let mut menu = AppMenu::new("editor".into(), 210.0, None);
        assert!(frame(&ctx, &mut menu, &tasks, None).is_none());
        assert!(frame(&ctx, &mut menu, &tasks, Some(Key::End)).is_none());
        assert!(frame(&ctx, &mut menu, &tasks, Some(Key::Enter)).is_none());
        assert!(menu.chooser == Some(Chooser::End));
        assert!(menu.confirmation.is_none());
        assert!(menu.selected.is_none());
    }

    #[test]
    fn previews_remain_single_window_menus_even_in_multi_window_groups() {
        let ctx = context();
        let tasks = [task(1, 21), task(2, 22)];
        let mut menu = AppMenu::new("editor".into(), 10.0, Some((2, 22)));
        assert!(frame(&ctx, &mut menu, &tasks, None).is_none());
        assert_eq!(menu.opened_windows.as_deref(), Some(&[(2, 22)][..]));
        assert!(matches!(
            frame(&ctx, &mut menu, &tasks, Some(Key::Enter)),
            Some(Action::WindowOp(Op::Activate, 2, 22))
        ));
        assert!(frame(&ctx, &mut menu, &tasks[..1], Some(Key::Enter)).is_none());
    }

    #[test]
    fn close_group_excludes_new_windows_and_reassigned_handles() {
        let mut menu = AppMenu::new("editor".into(), 210.0, None);
        let originals = [task(1, 21), task(2, 22), task(3, 23)];
        menu.capture(&originals.iter().collect::<Vec<_>>());
        let churn = [task(1, 99), task(2, 22), task(3, 23), task(4, 24)];
        let live = menu.live_windows(&churn.iter().collect::<Vec<_>>());
        assert!(matches!(
            menu.run_command(Command::CloseGroup, None, &live, None, None),
            Some(Action::CloseGroup(windows)) if windows == [(2, 22), (3, 23)]
        ));
    }
}
