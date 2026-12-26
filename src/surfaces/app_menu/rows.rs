//! The rows of the menu: which there are, how they look and the keyboard.
use super::*;
use crate::window_sets::{FORGET, KEEP};
pub(super) struct Row {
    command: Command,
    label: String,
    icon: Icon,
    enabled: bool,
    divider: bool,
    /// Shown under the pointer, where the label does not say everything.
    hint: Option<String>,
}

impl Row {
    pub(super) fn new(
        command: Command,
        label: impl Into<String>,
        icon: Icon,
        enabled: bool,
    ) -> Self {
        Self {
            command,
            label: label.into(),
            icon,
            enabled,
            divider: false,
            hint: None,
        }
    }

    fn section(mut self) -> Self {
        self.divider = true;
        self
    }
}

impl AppMenu {
    pub(super) fn draw_rows(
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
                            colors().danger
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
}

/// The recent files and the tasks of the app, above the commands.
pub(super) fn with_extras(extras: Option<&extras::Extras>, commands: Vec<Row>) -> Vec<Row> {
    let Some(extras) = extras else {
        return commands;
    };
    let recent = extras.recent.iter().enumerate().map(|(number, file)| {
        let name = file.file_name().unwrap_or(file.as_os_str());
        let mut row = Row::new(
            Command::Recent(number),
            name.to_string_lossy(),
            Icon::Document,
            true,
        );
        row.hint = Some(file.to_string_lossy().into_owned());
        row
    });
    let tasks = extras.tasks.iter().enumerate().map(|(number, (name, _))| {
        Row::new(Command::Task(number), name.as_str(), Icon::Create, true)
    });
    let mut rows: Vec<Row> = recent.collect();
    for (index, task) in tasks.enumerate() {
        rows.push(if index == 0 && !rows.is_empty() {
            task.section()
        } else {
            task
        });
    }
    for (index, command) in commands.into_iter().enumerate() {
        rows.push(if index == 0 && !rows.is_empty() {
            command.section()
        } else {
            command
        });
    }
    rows
}

/// The first `count` of the rows about the way an app opens, after those that
/// are about the window itself.
pub(super) fn with_rule(count: usize, mut commands: Vec<Row>) -> Vec<Row> {
    let rows = [
        (Command::Keep, KEEP, Icon::Open),
        (Command::Forget, FORGET, Icon::Close),
    ];
    let rows = rows.into_iter().take(count);
    let rows = rows.map(|(command, label, icon)| Row::new(command, label, icon, true));
    let end = commands.iter().position(|row| row.divider);
    let end = end.unwrap_or(commands.len());
    commands.splice(end..end, rows);
    commands
}

pub(super) fn menu_rows(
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
            ("Unpin from taskbar", Icon::Close)
        } else {
            ("Pin to taskbar", Icon::Pin)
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
        colors().danger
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
    if let Some(hint) = &row.hint {
        response.on_hover_text(hint)
    } else if matches!(row.command, Command::Choose | Command::ChooseWindow(_)) {
        response.on_hover_text(&row.label)
    } else {
        response
    }
}
