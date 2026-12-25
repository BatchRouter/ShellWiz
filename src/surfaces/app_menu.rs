use std::collections::HashMap;

use eframe::egui::{
    self, Align, Color32, Key, Modifiers, Rect, Response, Sense, Stroke, Ui, Vec2, WidgetInfo,
    WidgetType, vec2,
};
use wiz_ui::{CONTROL_HEIGHT, Icon, fonts};

use crate::{
    catalog::{Entry, Kind},
    tasks::{
        known_as,
        ops::{self, Op, PendingEnd},
        relaunch_entry,
    },
    window_sets::{self, Wish},
};

use super::{
    Action, BarApp, Task, View, app_key, at, bar_apps, clipped_text, colors, entry_icon, icon,
    panel, row_background, task_icon,
};

const WIDTH: f32 = 320.0;
const HEADER: f32 = 52.0;
const INSET: f32 = 7.0;
const DIVIDER: f32 = 7.0;
// Room for the recent files and tasks of an app above its window commands.
const MAX_BODY_HEIGHT: f32 = 640.0;
const DANGER: Color32 = Color32::from_rgb(255, 174, 160);

mod rows;
use rows::{Row, menu_rows};
mod extras;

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
    /// What the apps of the windows are known by.
    known: HashMap<WindowId, Option<String>>,
    extras: extras::Reading,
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
    /// New windows open like this one, or as usual again.
    Keep,
    Forget,
    Close,
    CloseGroup,
    End,
    CancelEnd,
    ConfirmEnd,
    Task(usize),
    Recent(usize),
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
            known: HashMap::new(),
            extras: Default::default(),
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
                + usize::from(has_location)
                + selected.map_or(0, |target| self.keeps(target));
            let dividers = usize::from(original > 0) * (1 + usize::from(has_entry || has_location));
            let message = if self.error.is_some() { 65.0 } else { 0.0 };
            let extra = self.extras.get().map_or(0.0, extras::Extras::height);
            rows as f32 * CONTROL_HEIGHT + dividers as f32 * DIVIDER + message + extra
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
                    if task.title == crate::settings::TITLE && task.pid == std::process::id() {
                        None
                    } else {
                        relaunch_entry(task)
                    }
                })
                .clone()
        });
        if let Some(task) = selected {
            let known = self.known.entry(window_id(task));
            known.or_insert_with(|| known_as(task));
        }
        let location = selected.and(executable.as_ref()).and_then(file_location);
        let entry = catalog_entry(&app, data).cloned().or(executable);
        if let Some(entry) = &entry
            && entry.path.extension().is_some_and(|ext| ext == "desktop")
        {
            self.extras.start(ui.ctx(), &entry.path);
        }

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
                #[cfg(target_os = "linux")]
                let program = format!("{}, process", confirmation.pending.program);
                #[cfg(not(target_os = "linux"))]
                let program = "Process";
                format!(
                    "{program} ID {}\n\nThis forces the entire process to close, including any other windows it owns. Unsaved work may be lost.\n\n{}",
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
            let commands = menu_rows(
                is_group,
                live_group.len(),
                selected,
                self.opened_windows
                    .as_ref()
                    .is_some_and(|windows| !windows.is_empty()),
                entry.is_some(),
                app.pin.is_some(),
                location.is_some(),
            );
            let keeps = selected.map_or(0, |task| self.keeps(window_id(task)));
            let commands = rows::with_rule(keeps, commands);
            (
                rows::with_extras(self.extras.get(), commands),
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

    /// How many rows there are about the way the app of this window opens.
    fn keeps(&self, target: WindowId) -> usize {
        let app = self.known.get(&target).and_then(Option::as_ref);
        app.map_or(0, |app| {
            1 + usize::from(window_sets::saved().rule(app).is_some())
        })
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
            #[cfg(target_os = "linux")]
            Command::Task(number) => {
                let (_, id) = self.extras.get()?.tasks.get(number)?;
                return Some(Action::AppTask(entry?, id.clone()));
            }
            #[cfg(target_os = "linux")]
            Command::Recent(number) => {
                let file = self.extras.get()?.recent.get(number)?;
                return Some(Action::OpenWith(entry?, vec![file.clone()]));
            }
            Command::OpenLocation => return location.map(Action::Launch),
            Command::Pin => return entry.map(Action::Pin),
            Command::Keep => {
                let (id, pid) = window_id(selected?);
                return Some(Action::Windows(Wish::Keep(id, pid)));
            }
            Command::Forget => {
                let app = self.known.get(&window_id(selected?))?.clone()?;
                return Some(Action::Windows(Wish::Forget(app)));
            }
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

#[cfg(test)]
mod tests;
