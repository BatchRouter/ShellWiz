use std::{borrow::Cow, hash::Hash};

use eframe::egui::{
    self, Align, Align2, Color32, Id, Key, Modifiers, Painter, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, Ui, Vec2, pos2, vec2,
};
use wiz_ui::{
    Product, fonts,
    icons::{self, Icon},
    mark,
};

use crate::{
    Action, View,
    art::start_mark,
    catalog::{Entry, Kind},
    model::{Appearance, Panel, SearchStyle},
    tasks::Task,
};

mod search_filters;
use search_filters::Scope;
mod window_picker;
pub(crate) use window_picker::WindowPicker;
mod previews;
pub(crate) use previews::Previews;
mod app_menu;
pub(crate) use app_menu::AppMenu;

fn colors() -> wiz_ui::Palette {
    wiz_ui::theme::current(Product::ShellWiz)
}
const RADIUS: f32 = 8.0;
const TASK_PITCH: f32 = 42.0;
const TASK_HEIGHT: f32 = 38.0;

pub struct Surfaces {
    pub hovered_group: Option<(String, f32)>,
    pub query: String,
    scope: Scope,
    all_apps: bool,
    selected: Option<usize>,
    focus_search: bool,
    reset_scroll: bool,
}

impl Default for Surfaces {
    fn default() -> Self {
        Self {
            hovered_group: None,
            query: String::new(),
            scope: Scope::All,
            all_apps: false,
            selected: None,
            focus_search: true,
            reset_scroll: true,
        }
    }
}

impl Surfaces {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn file_query(&self) -> &str {
        if self.scope.includes(Scope::Files) {
            &self.query
        } else {
            ""
        }
    }

    pub fn back_from_search(&mut self) -> bool {
        if !self.query.is_empty() {
            self.query.clear();
        } else if self.all_apps {
            self.all_apps = false;
        } else {
            return false;
        }
        self.scope = Scope::All;
        self.selected = None;
        self.focus_search = true;
        self.reset_scroll = true;
        true
    }

    pub fn bar(
        &mut self,
        ui: &mut Ui,
        data: &View<'_>,
        tray: &mut crate::tray::Tray,
        picker: Option<&mut WindowPicker>,
    ) -> Option<Action> {
        let indicator_width = tray.indicator_width(ui.ctx());
        self.bar_with_indicators(ui, data, indicator_width, picker, |ui, rect| {
            tray.indicators(ui, rect)
        })
    }

    pub(crate) fn bar_with_indicators(
        &mut self,
        ui: &mut Ui,
        data: &View<'_>,
        indicator_width: f32,
        mut picker: Option<&mut WindowPicker>,
        indicators: impl FnOnce(&mut Ui, Rect) -> String,
    ) -> Option<Action> {
        let surface = ui.max_rect();
        self.hovered_group = None;
        let show_date = data.appearance.show_date && !data.date.is_empty();
        let clock_width =
            taskbar_clock_width(ui.painter(), data.clock, show_date.then_some(data.date));
        let right = taskbar_right(surface, clock_width, indicator_width);
        let background = ui.interact(
            surface,
            ui.make_persistent_id("taskbar_background"),
            Sense::CLICK,
        );
        let painter = ui.painter();
        painter.rect_filled(surface, 0.0, colors().bg);
        crate::rainbow::paint(ui, surface);
        painter.hline(
            surface.x_range(),
            surface.top() + 0.5,
            Stroke::new(1.0_f32, colors().line),
        );
        let apps = bar_apps(data);
        let layout = taskbar_layout(
            surface,
            right.shortcuts.left() - 8.0,
            data.appearance,
            apps.len(),
        );
        let start = layout.start;
        let start_response = control(ui, start, "start", "Start");
        tray_background(painter, start, &start_response, data.panel == Panel::Start);
        start_mark(
            painter,
            square(start.center(), 23.0),
            data.appearance.start_mark,
        );
        let start_response = start_response.on_hover_text(shortcut_label("Start", data.hotkey));
        let mut action = if start_response.secondary_clicked() || background.secondary_clicked() {
            Some(Action::Settings)
        } else {
            start_response.clicked().then_some(Action::Toggle)
        };
        if layout
            .search
            .is_some_and(|rect| taskbar_search(ui, rect, data.hotkey).clicked())
        {
            action = Some(Action::Toggle);
        }

        let app_strip = layout.apps;
        if app_strip.width() > 0.0 && !apps.is_empty() {
            let selected = ui
                .scope_builder(egui::UiBuilder::new().max_rect(app_strip), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(app_strip));
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    egui::ScrollArea::horizontal()
                        .id_salt("app_strip")
                        .max_width(app_strip.width())
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let mut action = None;
                                for app in &apps {
                                    let (slot, _) = ui.allocate_exact_size(
                                        vec2(TASK_PITCH, TASK_HEIGHT),
                                        Sense::hover(),
                                    );
                                    if let Some(picker) = picker.as_deref_mut()
                                        && picker.key() == app.key
                                    {
                                        picker.follow(slot, app_strip);
                                    }
                                    action = bar_app(
                                        ui,
                                        slot.shrink2(vec2(1.0, 0.0)),
                                        app,
                                        data,
                                        &mut self.hovered_group,
                                    )
                                    .or(action);
                                }
                                action
                            })
                            .inner
                        })
                        .inner
                })
                .inner;
            action = selected.or(action);
        }

        let shortcuts = control(ui, right.shortcuts, "shortcuts", "Tray apps and services")
            .on_hover_text("Tray apps and services\nRight-click for desktop shortcuts");
        let shortcuts_open = matches!(data.panel, Panel::Shortcuts | Panel::TrayApps);
        let painter = ui.painter();
        tray_background(painter, right.shortcuts, &shortcuts, shortcuts_open);
        tray_caret(painter, right.shortcuts.center(), shortcuts_open);
        if shortcuts.clicked() {
            action = Some(Action::TrayApps);
        } else if shortcuts.secondary_clicked() {
            action = Some(Action::Shortcuts);
        }

        let count = if indicator_width > 70.0 { 3 } else { 2 };
        let width = right.status.width() / count as f32;
        panel(painter, right.status, 9.0, colors().surface, colors().line);
        for (i, (name, selected, command)) in [
            ("Network", Panel::Network, Action::Network),
            ("Audio mixer", Panel::Mixer, Action::Mixer),
            ("Quick settings", Panel::Quick, Action::Quick),
        ]
        .into_iter()
        .take(count)
        .enumerate()
        {
            let rect = at(
                right.status.left() + width * i as f32,
                right.status.top(),
                width,
                right.status.height(),
            );
            let response = control(ui, rect, ("status", i), name);
            if selected == data.panel || response.hovered() || response.has_focus() {
                let active = selected == data.panel || response.is_pointer_button_down_on();
                panel(
                    painter,
                    rect.shrink(1.0),
                    8.0,
                    if active {
                        colors().active
                    } else {
                        colors().hover
                    },
                    if active {
                        colors().accent
                    } else {
                        colors().line
                    },
                );
            }
            focus_ring(painter, rect, &response);
            if response.secondary_clicked() {
                action = Some(Action::Quick);
            } else if response.clicked() {
                action = Some(command);
            }
        }
        let status_tip = indicators(ui, right.status);
        ui.interact(right.status, ui.id().with("status_hint"), Sense::hover())
            .on_hover_text(format!("{status_tip}\nRight-click for quick settings"));

        let clock = right.clock;
        let calendar = control(ui, clock, "calendar", "Calendar");
        let painter = ui.painter();
        tray_background(painter, clock, &calendar, data.panel == Panel::Calendar);
        let position = clock.right_center() - vec2(9.0, 0.0);
        text(
            painter,
            position - vec2(0.0, if show_date { 7.5 } else { 0.0 }),
            Align2::RIGHT_CENTER,
            data.clock,
            14.0,
            fonts::LABEL,
            colors().text,
        );
        if show_date {
            text(
                painter,
                position + vec2(0.0, 8.5),
                Align2::RIGHT_CENTER,
                data.date,
                10.5,
                fonts::REGULAR,
                colors().muted,
            );
        }
        if calendar.on_hover_text("Calendar").clicked() {
            action = Some(Action::Calendar);
        }

        let notices = control(ui, right.notifications, "notifications", "Notifications");
        let notices_open = !data.shared && data.panel == Panel::Notifications;
        tray_background(painter, right.notifications, &notices, notices_open);
        tray_bell(
            painter,
            right.notifications.center(),
            notices_open || notices.hovered(),
        );
        let notice_title = if data.shared {
            if cfg!(windows) {
                "Open Windows notification center"
            } else {
                "Open notifications"
            }
        } else {
            "Open notifications"
        };
        if notices.on_hover_text(notice_title).clicked() {
            action = Some(Action::Notifications);
        }

        let desktop = control(ui, right.desktop, "show_desktop", "Show desktop");
        if desktop.hovered() || desktop.has_focus() {
            painter.rect_filled(
                right.desktop,
                0,
                if desktop.is_pointer_button_down_on() {
                    colors().active
                } else {
                    colors().surface
                },
            );
        }
        rule(
            painter,
            right.desktop.left() + 0.5,
            right.desktop.top() + 8.0,
            right.desktop.bottom() - 8.0,
        );
        focus_ring(painter, right.desktop, &desktop);
        if desktop.on_hover_text("Show desktop").clicked() {
            action = Some(Action::MinimizeAll);
        }
        action
    }

    pub fn menu(&mut self, ui: &mut Ui, data: &View<'_>) -> Option<Action> {
        let surface = ui.max_rect();
        let inset = if surface.width() < 400.0 { 14.0 } else { 27.0 };
        let left = surface.left() + inset;
        let right = surface.right() - inset;
        let top = surface.top();
        let footer_top = surface.bottom() - 55.0;
        let painter = ui.painter();
        painter.rect_filled(surface, 12.0, colors().panel);
        painter.rect_filled(
            Rect::from_min_max(pos2(surface.left(), footer_top), surface.right_bottom()),
            egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: 12,
                se: 12,
            },
            colors().bg,
        );
        painter.rect_stroke(
            surface,
            12.0,
            Stroke::new(1.0_f32, colors().line),
            StrokeKind::Inside,
        );
        painter.hline(
            surface.shrink(1.0).x_range(),
            footer_top,
            Stroke::new(1.0_f32, colors().line),
        );
        let search = at(left, top + 20.0, right - left, 43.0);
        let keys = self.search(ui, data, search);
        let query_present = !self.query.trim().is_empty();
        if !query_present {
            self.scope = Scope::All;
            let (label, icon) = if self.all_apps {
                ("Back", Icon::Back)
            } else {
                ("All apps", Icon::List)
            };
            let rect = at(right - 89.0, top + 77.0, 89.0, 28.0);
            if labeled_control(ui, rect, "all_apps", label, icon, true).clicked() {
                self.all_apps = !self.all_apps;
                self.selected = None;
                self.focus_search = true;
                self.reset_scroll = true;
            }
            if !self.all_apps && data.pins.len() > 1 && right - left >= 350.0 {
                text(
                    ui.painter(),
                    pos2(rect.left() - 12.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    "Drag pins to reorder",
                    11.0,
                    fonts::REGULAR,
                    colors().muted,
                );
            }
        }
        let heading = if query_present {
            "Search results"
        } else if self.all_apps {
            "All apps"
        } else {
            "Pinned"
        };
        if query_present {
            if self
                .scope
                .show(ui, at(left, top + 76., right - left, 30.), data.file_search)
            {
                self.selected = None;
                self.focus_search = true;
                self.reset_scroll = true;
                ui.ctx().request_repaint();
            }
        } else {
            text(
                ui.painter(),
                pos2(left + 2.0, top + 91.0),
                Align2::LEFT_CENTER,
                heading,
                15.0,
                fonts::HEADING,
                colors().text,
            );
        }
        let query = self.query.trim();
        let groups = menu_groups(data, self.all_apps, query, !keys.changed, self.scope);
        let searchable = self.all_apps || !query.is_empty();
        let searching = self.scope.includes(Scope::Files)
            && data.file_search
            && query.chars().count() >= 2
            && (data.searching || keys.changed);
        let count = groups.iter().map(|group| group.items.len()).sum::<usize>();
        self.selected = move_selection(self.selected, count, keys.move_by, searchable);
        let selected = self.selected;
        let mut action = selected
            .filter(|_| keys.launch || keys.pin)
            .and_then(|index| {
                groups
                    .iter()
                    .flat_map(|group| group.items.iter())
                    .nth(index)
                    .and_then(|item| item.action(keys.pin))
            });

        let mut body_bottom = footer_top - 9.0;
        if let Some(status) = data.status {
            body_bottom -= 36.0;
            let status_rect = at(left, body_bottom + 5.0, right - left, 30.0);
            panel(
                ui.painter(),
                status_rect,
                6.0,
                Color32::from_rgb(44, 35, 29),
                Color32::from_rgb(99, 73, 52),
            );
            icon(
                ui.painter(),
                pos2(left + 16.0, status_rect.center().y),
                16.0,
                Icon::Warning,
                Color32::from_rgb(255, 195, 139),
            );
            clipped_text(
                ui.painter(),
                at(
                    left + 31.0,
                    status_rect.top(),
                    status_rect.width() - 41.0,
                    30.0,
                ),
                status,
                12.0,
                fonts::REGULAR,
                colors().text,
                Align::Min,
            );
        }

        let body = Rect::from_min_max(pos2(left, top + 115.0), pos2(right, body_bottom));
        if body.height() > 0.0 {
            let reset_scroll = std::mem::take(&mut self.reset_scroll);
            let result = ui
                .scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(body));
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
                    let mut scroll = egui::ScrollArea::vertical()
                        .id_salt("launcher_content")
                        .max_height(body.height())
                        .auto_shrink([false, false]);
                    if reset_scroll {
                        scroll = scroll.vertical_scroll_offset(0.0);
                    }
                    scroll
                        .show(ui, |ui| {
                            let mut action = None;
                            let mut base_index = 0;
                            if groups.is_empty() {
                                empty_results(ui, searching, query, self.scope);
                            }
                            for group in &groups {
                                if let Some(a) = draw_group(
                                    ui,
                                    group,
                                    data,
                                    selected,
                                    base_index,
                                    keys.move_by != 0,
                                    heading,
                                ) {
                                    action = Some(a);
                                }
                                base_index += group.items.len();
                            }
                            if searching && count > 0 {
                                body_note(ui, "Searching indexed files…");
                            }
                            action
                        })
                        .inner
                })
                .inner;
            action = result.or(action);
        }

        let footer = at(left, footer_top + 10.0, right - left, 34.0);
        let action = footer_controls(ui, footer, data).or(action);
        if matches!(action, Some(Action::Pin(_))) {
            self.focus_search = true;
            ui.ctx().request_repaint();
        }
        action
    }

    fn search(&mut self, ui: &mut Ui, data: &View<'_>, rect: Rect) -> SearchKeys {
        let id = ui.make_persistent_id("launcher_search");
        if std::mem::take(&mut self.focus_search) {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
        let focused = ui.memory(|memory| memory.has_focus(id));
        let mut keys = if focused {
            ui.input_mut(|input| {
                let up = input.count_and_consume_key(Modifiers::NONE, Key::ArrowUp) as isize;
                let down = input.count_and_consume_key(Modifiers::NONE, Key::ArrowDown) as isize;
                let pin = input.consume_key(Modifiers::CTRL, Key::Enter);
                let launch = input.consume_key(Modifiers::NONE, Key::Enter);
                SearchKeys {
                    move_by: down - up,
                    launch,
                    pin,
                    changed: false,
                }
            })
        } else {
            SearchKeys::default()
        };
        panel(
            ui.painter(),
            rect,
            22.0,
            colors().bg,
            if focused {
                colors().accent
            } else {
                colors().line
            },
        );
        icon(
            ui.painter(),
            pos2(rect.left() + 22.0, rect.center().y),
            18.0,
            Icon::Search,
            if focused {
                colors().accent
            } else {
                colors().muted
            },
        );

        let right = rect.right() - if self.query.is_empty() { 12.0 } else { 38.0 };
        let edit_rect = Rect::from_min_max(
            pos2(rect.left() + 41.0, rect.top() + 2.0),
            pos2(right, rect.bottom() - 2.0),
        );
        let font = fonts::font(ui.ctx(), 14.0, fonts::REGULAR);
        let hint = if data.file_search {
            "Search apps, windows and files"
        } else {
            "Search apps, windows and places"
        };
        let response = ui.place(
            edit_rect,
            egui::TextEdit::singleline(&mut self.query)
                .id(id)
                .font(font)
                .text_color(colors().text)
                .hint_text(egui::RichText::new(hint).color(colors().muted))
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .vertical_align(Align::Center)
                .desired_width(edit_rect.width())
                .min_size(edit_rect.size())
                .return_key(None),
        );
        let clear = at(rect.right() - 34.0, rect.top() + 8.0, 27.0, 28.0);
        let cleared = !self.query.is_empty()
            && icon_control(
                ui,
                clear,
                "clear_search",
                "Clear search",
                Icon::Close,
                colors().muted,
            )
            .clicked();
        if cleared {
            self.query.clear();
            response.request_focus();
        }
        keys.changed = response.changed() || cleared;
        if keys.changed {
            crate::rainbow::hear(ui.ctx(), &self.query);
            self.selected = None;
            self.reset_scroll = true;
        }
        keys
    }
}

#[derive(Default)]
struct SearchKeys {
    move_by: isize,
    launch: bool,
    pin: bool,
    changed: bool,
}

struct TaskbarRight {
    shortcuts: Rect,
    status: Rect,
    clock: Rect,
    notifications: Rect,
    desktop: Rect,
}

fn taskbar_right(surface: Rect, clock_width: f32, indicator_width: f32) -> TaskbarRight {
    let mid_y = surface.center().y;
    let desktop = at(
        surface.right() - 12.0,
        surface.top(),
        12.0,
        surface.height(),
    );
    let notifications = at(desktop.left() - 39.0, mid_y - 18.0, 36.0, 36.0);
    let clock = at(
        notifications.left() - clock_width - 4.0,
        mid_y - 19.0,
        clock_width,
        38.0,
    );
    let status = at(
        clock.left() - indicator_width - 4.0,
        mid_y - 17.0,
        indicator_width,
        34.0,
    );
    let shortcuts = at(status.left() - 40.0, mid_y - 18.0, 36.0, 36.0);
    TaskbarRight {
        shortcuts,
        status,
        clock,
        notifications,
        desktop,
    }
}

fn taskbar_clock_width(painter: &Painter, clock: &str, date: Option<&str>) -> f32 {
    let width = |value: &str, points, weight| {
        painter
            .layout_no_wrap(
                value.to_owned(),
                fonts::font(painter.ctx(), points, weight),
                colors().text,
            )
            .size()
            .x
    };
    let clock = width(clock, 14.0, fonts::LABEL);
    let date = date.map_or(0.0, |date| width(date, 10.5, fonts::REGULAR));
    (clock.max(date).ceil() + 18.0).max(56.0)
}

fn tray_background(painter: &Painter, rect: Rect, response: &Response, selected: bool) {
    if selected || response.is_pointer_button_down_on() {
        panel(painter, rect, RADIUS, colors().surface, colors().line);
        focus_ring(painter, rect, response);
    } else {
        quiet_background(painter, rect, response);
    }
}

fn tray_caret(painter: &Painter, center: Pos2, expanded: bool) {
    let direction = if expanded { 1.0 } else { -1.0 };
    painter.add(egui::Shape::line(
        vec![
            center + vec2(-4.5, -direction * 2.0),
            center + vec2(0.0, direction * 2.0),
            center + vec2(4.5, -direction * 2.0),
        ],
        Stroke::new(
            1.6_f32,
            if expanded {
                colors().accent
            } else {
                colors().muted
            },
        ),
    ));
}

fn tray_bell(painter: &Painter, center: Pos2, emphasized: bool) {
    let color = if emphasized {
        colors().accent
    } else {
        colors().muted
    };
    let dome = [
        (-6.5, 3.5),
        (-5.1, 1.8),
        (-4.6, -2.0),
        (-3.8, -4.1),
        (-2.2, -5.3),
        (0.0, -5.7),
        (2.2, -5.3),
        (3.8, -4.1),
        (4.6, -2.0),
        (5.1, 1.8),
        (6.5, 3.5),
        (6.5, 4.4),
        (-6.5, 4.4),
    ];
    painter.add(egui::Shape::closed_line(
        dome.into_iter().map(|(x, y)| center + vec2(x, y)).collect(),
        Stroke::new(1.45_f32, color),
    ));
    painter.line_segment(
        [center + vec2(0., -7.4), center + vec2(0., -5.8)],
        Stroke::new(1.45_f32, color),
    );
    painter.circle_filled(center + vec2(0., 6.7), 1.2, color);
}

struct TaskbarLayout {
    start: Rect,
    search: Option<Rect>,
    apps: Rect,
}

fn taskbar_layout(
    surface: Rect,
    row_right: f32,
    appearance: Appearance,
    app_count: usize,
) -> TaskbarLayout {
    let row_left = surface.left() + 8.0;
    let row_available = (row_right - row_left).max(0.0);
    let start_width = 40.0;
    let preferred_search_width: f32 = match appearance.search {
        SearchStyle::Box if surface.width() >= 710.0 => 152.0,
        SearchStyle::Box if surface.width() >= 485.0 => 104.0,
        SearchStyle::Box | SearchStyle::Icon => 37.0,
        SearchStyle::Hidden => 0.0,
    };
    let search_width = preferred_search_width.min((row_available - start_width - 8.0).max(0.0));
    let search_width = if search_width >= 25.0 {
        search_width
    } else {
        0.0
    };
    let controls = start_width
        + 4.0
        + if search_width > 0.0 {
            search_width + 4.0
        } else {
            0.0
        };
    let desired = controls + app_count as f32 * TASK_PITCH;
    let center = surface.center();
    // Start centered. As the strip fills, spend the empty space on the left
    // before introducing a scrollbar or hiding any running apps.
    let row_width = desired.min(row_available);
    let x = if appearance.left {
        row_left
    } else {
        (center.x - row_width * 0.5).clamp(row_left, (row_right - row_width).max(row_left))
    };
    let row_top = center.y - TASK_HEIGHT * 0.5;
    let start = at(x, row_top, start_width, TASK_HEIGHT);
    let search =
        (search_width > 0.0).then(|| at(start.right() + 4.0, center.y - 16.0, search_width, 32.0));
    let apps_left = x + controls;
    let apps = at(
        apps_left,
        row_top,
        (row_width - controls).max(0.0),
        TASK_HEIGHT + 3.0,
    );
    TaskbarLayout {
        start,
        search,
        apps,
    }
}

fn taskbar_search(ui: &Ui, rect: Rect, shortcut: &str) -> Response {
    let response = control(ui, rect, "search_toggle", "Search");
    let painter = ui.painter();
    let show_label = rect.width() >= 78.0;
    if show_label {
        let fill = if response.hovered() {
            colors().panel
        } else {
            colors().bg
        };
        panel(painter, rect, 16.0, fill, colors().line);
        if response.has_focus() {
            painter.rect_stroke(
                rect,
                16.0,
                Stroke::new(1.0_f32, colors().accent),
                StrokeKind::Inside,
            );
        }
        icon(
            painter,
            rect.left_center() + vec2(17.0, 0.0),
            17.0,
            Icon::Search,
            colors().accent,
        );
        text(
            painter,
            rect.left_center() + vec2(31.0, 0.0),
            Align2::LEFT_CENTER,
            "Search",
            12.5,
            fonts::REGULAR,
            colors().muted,
        );
    } else {
        quiet_background(painter, rect, &response);
        icon(painter, rect.center(), 18.0, Icon::Search, colors().accent);
    }
    response.on_hover_text(shortcut_label("Search", shortcut))
}

fn move_selection(
    selected: Option<usize>,
    count: usize,
    delta: isize,
    preselect: bool,
) -> Option<usize> {
    if count == 0 || (selected.is_none() && delta == 0 && !preselect) {
        return None;
    }
    let start = selected.map_or(if delta > 0 { -1 } else { 0 }, |index| {
        index.min(count - 1) as isize
    });
    Some((start + delta).rem_euclid(count as isize) as usize)
}

#[derive(Clone, Copy)]
enum MenuItem<'a> {
    Entry(&'a Entry),
    Task(&'a Task),
}

impl MenuItem<'_> {
    fn action(self, pin: bool) -> Option<Action> {
        match (self, pin) {
            (Self::Entry(entry), false) => Some(Action::Launch(entry.clone())),
            (Self::Entry(entry), true) => Some(Action::Pin(entry.clone())),
            (Self::Task(task), false) => Some(Action::Task(task.id)),
            (Self::Task(_), true) => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GroupLayout {
    Tiles,
    Places,
    Rows,
}

struct Group<'a> {
    label: &'static str,
    layout: GroupLayout,
    items: Vec<MenuItem<'a>>,
}

fn menu_groups<'a>(
    data: &View<'a>,
    all: bool,
    query: &str,
    files_current: bool,
    scope: Scope,
) -> Vec<Group<'a>> {
    let task_items = |query: Option<&SearchQuery>| {
        data.tasks
            .iter()
            .filter(|task| {
                query.is_none_or(|query| {
                    query.rank(&task.app, true).is_some()
                        || query
                            .rank(&format!("{} {}", task.app, task.title), false)
                            .is_some()
                })
            })
            .map(MenuItem::Task)
            .collect()
    };
    let mut groups = if query.is_empty() {
        if all {
            vec![group("All apps", GroupLayout::Rows, data.apps)]
        } else {
            vec![
                group("Pinned", GroupLayout::Tiles, data.pins),
                Group {
                    label: "Places",
                    layout: GroupLayout::Places,
                    items: data
                        .places
                        .iter()
                        .filter(|place| !data.pins.iter().any(|entry| entry.path == place.path))
                        .map(MenuItem::Entry)
                        .collect(),
                },
                Group {
                    label: "Open windows",
                    layout: GroupLayout::Rows,
                    items: task_items(None),
                },
            ]
        }
    } else {
        let query = SearchQuery::new(query);
        let mut groups = Vec::new();
        if scope.includes(Scope::Apps) {
            groups.push(matching("Apps", data.apps, data.pins, &query));
        }
        if scope.includes(Scope::Windows) {
            groups.push(Group {
                label: "Open windows",
                layout: GroupLayout::Rows,
                items: task_items(Some(&query)),
            });
        }
        if scope.includes(Scope::Places) {
            groups.push(matching("Places", data.places, data.pins, &query));
        }
        if scope.includes(Scope::Files) && files_current && data.file_search {
            groups.push(group("Files and folders", GroupLayout::Rows, data.files));
        }
        groups
    };
    groups.retain(|group| !group.items.is_empty() || group.layout == GroupLayout::Tiles);
    groups
}

fn group<'a>(label: &'static str, layout: GroupLayout, entries: &'a [Entry]) -> Group<'a> {
    Group {
        label,
        layout,
        items: entries.iter().map(MenuItem::Entry).collect(),
    }
}

fn matching<'a>(
    label: &'static str,
    entries: &'a [Entry],
    pins: &[Entry],
    query: &SearchQuery,
) -> Group<'a> {
    let mut scored: Vec<_> = entries
        .iter()
        .filter_map(|entry| {
            let app = entry.kind == Kind::App;
            let name_rank = query.rank(&entry.label, app);
            let stem_rank = entry
                .path
                .file_stem()
                .filter(|_| app)
                .and_then(|stem| query.rank(&stem.to_string_lossy(), true));
            // Users coming from the Windows shell often search for Explorer.
            let aliases = if app
                && (filewiz_named(&entry.label)
                    || entry
                        .path
                        .file_name()
                        .is_some_and(|s| s.eq_ignore_ascii_case("explorer.exe")))
            {
                &["Files", "File Explorer", "Windows Explorer", "explorer.exe"][..]
            } else {
                &[]
            };
            let rank = name_rank
                .into_iter()
                .chain(stem_rank)
                .chain(aliases.iter().filter_map(|name| query.rank(name, false)))
                .min()?;
            let pin_order = pins
                .iter()
                .position(|pin| pin.path == entry.path)
                .unwrap_or(usize::MAX);
            Some(((rank, pin_order), MenuItem::Entry(entry)))
        })
        .collect();
    scored.sort_by_key(|(rank, _)| *rank);
    Group {
        label,
        layout: GroupLayout::Rows,
        items: scored.into_iter().map(|(_, item)| item).collect(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum MatchRank {
    Exact,
    Prefix,
    WordPrefix,
    Contains,
    Initials,
    Typo,
}

struct SearchQuery {
    text: String,
    terms: Vec<String>,
    compact: Vec<char>,
}

impl SearchQuery {
    fn new(query: &str) -> Self {
        let text = query.to_lowercase();
        let terms: Vec<String> = text
            .split_whitespace()
            .map(|term| {
                term.chars()
                    .filter(|character| character.is_alphanumeric())
                    .collect()
            })
            .filter(|term: &String| !term.is_empty())
            .collect();
        let compact = terms.iter().flat_map(|term| term.chars()).collect();
        Self {
            text,
            terms,
            compact,
        }
    }

    fn rank(&self, label: &str, fuzzy: bool) -> Option<MatchRank> {
        let lowered = label.to_lowercase();
        if lowered == self.text {
            return Some(MatchRank::Exact);
        }
        if lowered.starts_with(&self.text) {
            return Some(MatchRank::Prefix);
        }
        let words = search_words(label);
        if !self.compact.is_empty()
            && self
                .compact
                .iter()
                .copied()
                .eq(words.iter().flat_map(|word| word.chars()))
        {
            return Some(MatchRank::Exact);
        }
        if self.terms.len() == 1 && words.iter().any(|word| word.starts_with(&self.terms[0])) {
            return Some(MatchRank::WordPrefix);
        }
        if self
            .text
            .split_whitespace()
            .all(|word| lowered.contains(word))
        {
            return Some(MatchRank::Contains);
        }
        if !self.terms.is_empty() && ordered_terms(&self.terms, &words) {
            return Some(MatchRank::Initials);
        }
        if fuzzy && self.compact.len() >= 4 {
            let full_name: Vec<char> = words.iter().flat_map(|word| word.chars()).collect();
            let candidates = lowered.split(|character: char| !character.is_alphanumeric());
            if one_edit(&self.compact, &full_name)
                || candidates
                    .filter(|word| !word.is_empty())
                    .any(|word| one_edit(&self.compact, &word.chars().collect::<Vec<_>>()))
            {
                return Some(MatchRank::Typo);
            }
        }
        None
    }
}

fn search_words(label: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut word = String::new();
    let mut previous_lowercase = false;
    for character in label.chars() {
        if (!character.is_alphanumeric() || (character.is_uppercase() && previous_lowercase))
            && !word.is_empty()
        {
            parts.push(std::mem::take(&mut word));
        }
        if character.is_alphanumeric() {
            word.extend(character.to_lowercase());
        }
        previous_lowercase = character.is_lowercase() || character.is_numeric();
    }
    if !word.is_empty() {
        parts.push(word);
    }
    parts
}

fn ordered_terms(terms: &[String], words: &[String]) -> bool {
    let mut after = 0;
    for term in terms {
        let Some(next) = (after..words.len()).find_map(|start| {
            if words[start].starts_with(term) {
                return Some(start + 1);
            }
            let count = term.chars().count();
            let initials = words.get(start..start + count)?;
            (count > 1
                && initials
                    .iter()
                    .zip(term.chars())
                    .all(|(word, initial)| word.starts_with(initial)))
            .then_some(start + count)
        }) else {
            return false;
        };
        after = next;
    }
    true
}

fn one_edit(a: &[char], b: &[char]) -> bool {
    if a.len().min(b.len()) < 4 || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let first = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    match a.len().cmp(&b.len()) {
        std::cmp::Ordering::Less => a[first..] == b[first + 1..],
        std::cmp::Ordering::Greater => a[first + 1..] == b[first..],
        std::cmp::Ordering::Equal => {
            first == a.len()
                || a[first + 1..] == b[first + 1..]
                || (first + 1 < a.len()
                    && a[first] == b[first + 1]
                    && a[first + 1] == b[first]
                    && a[first + 2..] == b[first + 2..])
        }
    }
}

fn draw_group(
    ui: &mut Ui,
    group: &Group<'_>,
    data: &View<'_>,
    selected: Option<usize>,
    base_index: usize,
    scroll: bool,
    fixed_heading: &str,
) -> Option<Action> {
    let width = ui.available_width() - 10.0;
    if group.label != fixed_heading {
        let (heading, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
        text(
            ui.painter(),
            pos2(heading.left() + 2.0, heading.top() + 10.0),
            Align2::LEFT_CENTER,
            group.label,
            14.0,
            fonts::HEADING,
            colors().text,
        );
    }
    if group.items.is_empty() {
        body_note(ui, "Open All apps to pin an app here.");
        ui.add_space(14.0);
        return None;
    }
    let (columns, height, gap) = match group.layout {
        GroupLayout::Tiles => (((width + 7.0) / 78.0).clamp(1.0, 6.0) as usize, 82.0, 7.0),
        GroupLayout::Places => (((width + 6.0) / 145.0).clamp(1.0, 3.0) as usize, 37.0, 6.0),
        GroupLayout::Rows => (1, 44.0, 4.0),
    };
    let item_width = (width - (columns - 1) as f32 * gap) / columns as f32;
    let mut action = None;
    for (row_index, row) in group.items.chunks(columns).enumerate() {
        let (row_rect, _) = ui.allocate_exact_size(vec2(width, height + gap), Sense::hover());
        for (column, item) in row.iter().enumerate() {
            let index = base_index + row_index * columns + column;
            let rect = at(
                row_rect.left() + column as f32 * (item_width + gap),
                row_rect.top(),
                item_width,
                height,
            );
            let selected = selected == Some(index);
            if selected && scroll {
                ui.scroll_to_rect(rect, None);
            }
            if ui.is_rect_visible(rect) {
                let result = match item {
                    MenuItem::Entry(entry) => entry_button(
                        ui,
                        rect,
                        entry,
                        group,
                        data,
                        selected,
                        (group.layout == GroupLayout::Tiles && data.pins.len() > 1)
                            .then_some(index - base_index),
                    ),
                    MenuItem::Task(task) => window_button(ui, rect, task, data, selected),
                };
                action = result.or(action);
            }
        }
    }
    ui.add_space(14.0);
    action
}

struct PinDrag(usize);

fn draw_pin(painter: &Painter, center: Pos2, pinned: bool, color: Color32) {
    let ink = if pinned { colors().accent } else { color };
    let stroke = Stroke::new(1.35_f32, ink);
    // Draw the two plates and central post as a tilted thumbtack.
    let point = |x: f32, y: f32| center + vec2(x - y, x + y) * std::f32::consts::FRAC_1_SQRT_2;
    let head = vec![
        point(-2.6, -6.),
        point(2.6, -6.),
        point(3., -0.8),
        point(-3., -0.8),
    ];
    let foot = vec![
        point(-3., -0.8),
        point(3., -0.8),
        point(5., 1.8),
        point(-5., 1.8),
    ];
    let fill = if pinned { ink } else { Color32::TRANSPARENT };
    for vertices in [head, foot] {
        painter.add(egui::Shape::convex_polygon(vertices, fill, stroke));
    }
    painter.line_segment([point(0., 2.), point(0., 7.5)], stroke);
}

fn entry_button(
    ui: &Ui,
    rect: Rect,
    entry: &Entry,
    group: &Group<'_>,
    data: &View<'_>,
    selected: bool,
    pin_index: Option<usize>,
) -> Option<Action> {
    let id = (group.label, &entry.path, &entry.label);
    let tile = group.layout == GroupLayout::Tiles;
    let pinned = data.pins.iter().any(|pin| pin.path == entry.path);
    let pin = if tile {
        at(rect.right() - 25.0, rect.top() + 4.0, 21.0, 22.0)
    } else {
        at(rect.right() - 32.0, rect.center().y - 12.0, 25.0, 24.0)
    };
    let response = if pin_index.is_some() {
        control_with_sense(ui, rect, id, &entry.label, Sense::click_and_drag())
    } else {
        control(ui, rect, id, &entry.label)
    };
    let painter = ui.painter();
    row_background(
        painter,
        rect,
        &response,
        selected,
        group.layout == GroupLayout::Places,
    );
    if tile {
        entry_icon(
            painter,
            pos2(rect.center().x, rect.top() + 30.0),
            38.0,
            entry,
            data,
        );
        clipped_text(
            painter,
            at(
                rect.left() + 4.0,
                rect.bottom() - 25.0,
                rect.width() - 8.0,
                19.0,
            ),
            match entry.label.as_str() {
                "Visual Studio Code" => "VS Code",
                "Google Chrome" => "Chrome",
                "Windows Terminal" => "Terminal",
                "Microsoft Edge" => "Edge",
                "Windows PowerShell" => "PowerShell",
                other => other,
            },
            11.5,
            fonts::LABEL,
            colors().text,
            Align::Center,
        );
    } else {
        let details = group.label == "Files and folders";
        entry_icon(
            painter,
            pos2(rect.left() + 22.0, rect.center().y),
            25.0,
            entry,
            data,
        );
        clipped_text(
            painter,
            at(
                rect.left() + 43.0,
                rect.top() + if details { 4.0 } else { 0.0 },
                rect.width() - 78.0,
                if details { 19.0 } else { rect.height() },
            ),
            &entry.label,
            13.0,
            fonts::LABEL,
            colors().text,
            Align::Min,
        );
        if details {
            let path = entry
                .path
                .parent()
                .unwrap_or(&entry.path)
                .display()
                .to_string();
            let width = rect.width() - 78.0;
            let font = fonts::font(painter.ctx(), 10.5, fonts::REGULAR);
            let path = elide_path(&path, |value| {
                painter
                    .layout_no_wrap(value.to_owned(), font.clone(), colors().muted)
                    .size()
                    .x
                    <= width
            });
            clipped_text(
                painter,
                at(rect.left() + 43.0, rect.top() + 24.0, width, 14.0),
                &path,
                10.5,
                fonts::REGULAR,
                colors().muted,
                Align::Min,
            );
        }
    }

    if let Some(target) = pin_index {
        response.dnd_set_drag_payload(PinDrag(target));
        if response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if let Some(source) = response
            .dnd_hover_payload::<PinDrag>()
            .filter(|source| source.0 != target)
        {
            let x = if source.0 < target {
                rect.right() - 0.5
            } else {
                rect.left() + 0.5
            };
            painter.line_segment(
                [pos2(x, rect.top() + 6.0), pos2(x, rect.bottom() - 6.0)],
                Stroke::new(2.0_f32, colors().accent),
            );
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if let Some(source) = response
            .dnd_release_payload::<PinDrag>()
            .filter(|source| source.0 != target && source.0 < data.pins.len())
        {
            return Some(Action::MovePin(source.0, target));
        }
    }

    let pin_label = if pinned {
        "Unpin from Start"
    } else {
        "Pin to Start"
    };
    let pin_response = control(
        ui,
        pin,
        (id, "pin"),
        &format!("{}: {}", entry.label, pin_label),
    );
    let color = if pin_response.hovered() || pin_response.has_focus() {
        colors().accent
    } else {
        colors().muted
    };
    if pin_response.hovered()
        || pin_response.has_focus()
        || response.hovered()
        || selected
        || group.layout == GroupLayout::Rows
    {
        quiet_background(painter, pin, &pin_response);
        draw_pin(painter, pin.center(), pinned, color);
    }
    if pin_response
        .on_hover_text(format!("{pin_label} (Ctrl+Enter)"))
        .clicked()
    {
        Some(Action::Pin(entry.clone()))
    } else if response
        .on_hover_text(if pin_index.is_some() {
            format!("{}\nDrag to reorder", entry.path.display())
        } else {
            entry.path.display().to_string()
        })
        .clicked()
    {
        Some(Action::Launch(entry.clone()))
    } else {
        None
    }
}

fn elide_path(path: &str, mut fits: impl FnMut(&str) -> bool) -> Cow<'_, str> {
    if fits(path) {
        return Cow::Borrowed(path);
    }
    let prefix = if matches!(
        path.as_bytes(),
        [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\' | b'/', ..]
    ) {
        &path[..3]
    } else if path.starts_with("\\\\") {
        "\\\\"
    } else {
        ""
    };
    let mut best = None;
    for (separator, _) in path.rmatch_indices(['\\', '/']) {
        let shortened = format!("{prefix}…{}", &path[separator..]);
        if !fits(&shortened) {
            break;
        }
        best = Some(shortened);
    }
    best.map_or(Cow::Borrowed(path), Cow::Owned)
}

fn window_button(
    ui: &Ui,
    rect: Rect,
    task: &Task,
    data: &View<'_>,
    selected: bool,
) -> Option<Action> {
    let response = control(ui, rect, ("window", task.id), &task.title);
    let painter = ui.painter();
    row_background(painter, rect, &response, selected, false);
    task_icon(
        painter,
        pos2(rect.left() + 22.0, rect.center().y),
        24.0,
        task,
        data,
    );
    clipped_text(
        painter,
        at(
            rect.left() + 43.0,
            rect.top() + 5.0,
            rect.width() - 70.0,
            17.0,
        ),
        &task.title,
        13.0,
        fonts::LABEL,
        colors().text,
        Align::Min,
    );
    let app = if task.app.is_empty() {
        "Window"
    } else {
        &task.app
    };
    let state = if task.minimized {
        format!("{app} · Minimized")
    } else {
        app.to_owned()
    };
    clipped_text(
        painter,
        at(
            rect.left() + 43.0,
            rect.top() + 23.0,
            rect.width() - 70.0,
            14.0,
        ),
        &state,
        10.5,
        fonts::REGULAR,
        colors().muted,
        Align::Min,
    );
    if task.id == data.active {
        painter.circle_filled(
            pos2(rect.right() - 13.0, rect.center().y),
            2.5,
            colors().accent,
        );
    } else if response.hovered() || selected {
        icon(
            painter,
            pos2(rect.right() - 13.0, rect.center().y),
            13.0,
            Icon::ChevronRight,
            colors().accent,
        );
    }
    response
        .on_hover_text(&task.title)
        .clicked()
        .then_some(Action::Task(task.id))
}

struct BarApp<'a> {
    key: String,
    pin: Option<&'a Entry>,
    windows: Vec<&'a Task>,
}

impl BarApp<'_> {
    fn label(&self) -> &str {
        self.pin
            .map(|pin| pin.label.as_str())
            .or_else(|| self.windows.first().map(|window| window.app.as_str()))
            .filter(|label| !label.is_empty())
            .unwrap_or("Application")
    }

    fn click_action(&self, active: isize, center_x: f32, cycle: bool) -> Option<Action> {
        if self.windows.len() > 1 && !cycle {
            return Some(Action::WindowGroup(self.key.clone(), center_x));
        }
        self.window_to_activate(active)
            .map(|window| Action::Task(window.id))
            .or_else(|| self.pin.map(|entry| Action::Launch(entry.clone())))
    }

    fn window_to_activate(&self, active: isize) -> Option<&Task> {
        if let Some(index) = self.windows.iter().position(|window| window.id == active) {
            return self.windows.get((index + 1) % self.windows.len()).copied();
        }
        self.windows
            .iter()
            .find(|window| !window.minimized)
            .copied()
            .or_else(|| self.windows.first().copied())
    }
}

fn bar_apps<'a>(data: &View<'a>) -> Vec<BarApp<'a>> {
    let mut groups: Vec<BarApp<'_>> = Vec::new();
    let pins = data.taskbar_pins.unwrap_or(data.pins);
    let limit = if data.taskbar_pins.is_some() {
        pins.len()
    } else {
        crate::model::DEFAULT_BAR_PINS
    };
    for pin in pins
        .iter()
        .filter(|entry| entry.kind == Kind::App)
        .take(limit)
    {
        let key = app_key(&pin.label);
        if groups.iter().all(|group| group.key != key) {
            groups.push(BarApp {
                key,
                pin: Some(pin),
                windows: Vec::new(),
            });
        }
    }
    for task in data.tasks {
        let key = app_key(&task.app);
        let existing = if key.is_empty() || key == "application" {
            None
        } else {
            groups
                .iter()
                .position(|group| group.key == key)
                .or_else(|| {
                    groups.iter().position(|group| {
                        group
                            .pin
                            .filter(|pin| !filewiz_named(&pin.label))
                            .and_then(|pin| pin.path.file_stem()?.to_str())
                            .is_some_and(|stem| app_key(stem) == key)
                    })
                })
        };
        if let Some(index) = existing {
            groups[index].windows.push(task);
        } else {
            let key = if key.is_empty() || key == "application" {
                format!("window-{}", task.id)
            } else {
                key
            };
            groups.push(BarApp {
                key,
                pin: None,
                windows: vec![task],
            });
        }
    }
    if !data.appearance.show_pins {
        groups.retain(|group| !group.windows.is_empty());
    }
    groups
}

fn app_key(label: &str) -> String {
    let key: String = label
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    match key.as_str() {
        "chrome" => "googlechrome".into(),
        "code" => "visualstudiocode".into(),
        "msedge" | "edge" => "microsoftedge".into(),
        "calc" | "calculatorapp" => "calculator".into(),
        "explorer" => "fileexplorer".into(),
        "terminal" | "wt" => "windowsterminal".into(),
        "zipwizdesktop" => "zipwiz".into(),
        "filewizdesktop" | "shellwizfiles" => "filewiz".into(),
        _ => key,
    }
}

fn bar_app(
    ui: &Ui,
    rect: Rect,
    app: &BarApp<'_>,
    data: &View<'_>,
    hovered: &mut Option<(String, f32)>,
) -> Option<Action> {
    let window = app
        .windows
        .iter()
        .find(|window| window.id == data.active)
        .copied()
        .or_else(|| app.windows.first().copied());
    let label = app.label();
    let response = control(ui, rect, ("app_group", &app.key), label);
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let painter = ui.painter();
    let active = window.is_some_and(|window| window.id == data.active && !window.minimized);
    let shown = if active { 1.0 } else { hover(&response) };
    if shown > 0.0 {
        let fill = if active {
            colors().surface
        } else {
            colors().panel
        };
        panel(
            painter,
            rect,
            8.0,
            fill.gamma_multiply(shown),
            colors().line.gamma_multiply(shown),
        );
    }
    focus_ring(painter, rect, &response);
    let center = rect.center() - vec2(0.0, 2.0);
    if let Some(entry) = app.pin.filter(|entry| {
        filewiz_named(&entry.label)
            || product_named(&entry.label).is_some()
            || (data.appearance.sunset_icons && entry_id(entry, data).is_some())
            || data.app_icons.get(&entry.path).is_some_and(|pin| {
                let task = window.and_then(|task| data.icons.get(&task.id));
                pin.prefer_pin(task)
            })
    }) {
        entry_icon(painter, center, 26.0, entry, data);
    } else if let Some(window) = window {
        task_icon(painter, center, 26.0, window, data);
    } else if let Some(entry) = app.pin {
        entry_icon(painter, center, 26.0, entry, data);
    }
    if !app.windows.is_empty() {
        let multiple = app.windows.len() > 1;
        running_indicator(painter, rect, response.id, active, multiple);
    }
    let anchor = rect.intersect(ui.clip_rect()).center().x;
    if response.secondary_clicked() {
        return Some(Action::TaskMenu(app.key.clone(), anchor, None));
    }
    if matches!(data.panel, Panel::Closed | Panel::Previews)
        && app.windows.len() > 1
        && response.hovered()
        && !ui.input(|i| i.pointer.any_down())
    {
        *hovered = Some((app.key.clone(), anchor));
    }
    let response = if data.panel == Panel::Closed && app.windows.len() <= 1 {
        response.on_hover_text(window.map_or(label, |task| task.title.as_str()))
    } else {
        response
    };
    if response.clicked() {
        let cycle = response.clicked_by(egui::PointerButton::Primary)
            && ui.input(|input| input.modifiers.ctrl);
        return app.click_action(data.active, anchor, cycle);
    }
    None
}

fn running_indicator(painter: &Painter, rect: Rect, id: Id, active: bool, multiple: bool) {
    let width = if active {
        17.0
    } else if multiple {
        9.0
    } else {
        6.0
    };
    let ctx = painter.ctx();
    let time = ctx.global_style().animation_time;
    let width = ctx.animate_value_with_time(id.with("running"), width, 1.5 * time);
    let color = if active {
        colors().accent
    } else {
        colors().muted
    };
    painter.rect_filled(
        at(
            rect.center().x - width * 0.5,
            rect.bottom() - 3.0,
            width,
            2.0,
        ),
        1.0,
        color,
    );
    if multiple {
        painter.circle_filled(
            pos2(rect.center().x + width * 0.5 + 3.5, rect.bottom() - 2.0),
            1.0,
            colors().accent,
        );
    }
}

fn shortcut_label(label: &str, hotkey: &str) -> String {
    if hotkey.is_empty() {
        label.to_owned()
    } else {
        format!("{label} ({hotkey})")
    }
}

fn footer_controls(ui: &Ui, rect: Rect, data: &View<'_>) -> Option<Action> {
    let painter = ui.painter();
    crate::sunset::paint(
        painter,
        square(rect.left_center() + vec2(13.0, 0.0), 25.0),
        "user-accounts",
    );
    let name = if data.session {
        "Separate desktop"
    } else {
        shellwiz::person()
    };
    text(
        painter,
        rect.left_center() + vec2(33.0, 0.0),
        Align2::LEFT_CENTER,
        name,
        12.5,
        fonts::LABEL,
        colors().text,
    );
    let exit = at(rect.right() - 30.0, rect.top(), 30.0, rect.height());
    // Without a taskbar underneath, signing out in the power menu is the way out.
    let closable = !crate::desktop::own_session();
    let settings = if closable {
        at(exit.left() - 36.0, rect.top(), 30.0, rect.height())
    } else {
        exit
    };
    let label = if data.session {
        "Leave separate desktop"
    } else {
        "Exit taskbar"
    };
    if closable && icon_control(ui, exit, "menu_exit", label, Icon::Close, colors().muted).clicked()
    {
        return Some(Action::Exit);
    }
    if icon_control(
        ui,
        settings,
        "menu_settings",
        "Settings",
        Icon::Settings,
        colors().muted,
    )
    .clicked()
    {
        return Some(Action::Settings);
    }
    #[cfg(not(windows))]
    if let Some(action) = crate::power_menu::button(
        ui,
        at(settings.left() - 92.0, rect.top(), 86.0, rect.height()),
    ) {
        return Some(action);
    }
    if cfg!(windows) && !data.session {
        let show_label = rect.width() >= 340.0;
        let width = if show_label { 153.0 } else { 30.0 };
        let session = at(
            settings.left() - width - 6.0,
            rect.top(),
            width,
            rect.height(),
        );
        let response = if show_label {
            labeled_control(
                ui,
                session,
                "session",
                "Separate desktop…",
                Icon::Application,
                false,
            )
            .on_hover_text("Open a separate desktop")
        } else {
            icon_control(
                ui,
                session,
                "session",
                "Open a separate desktop",
                Icon::Application,
                colors().muted,
            )
        };
        if response.clicked() {
            return Some(Action::Session);
        }
    }
    None
}

fn empty_results(ui: &mut Ui, searching: bool, query: &str, scope: Scope) {
    let (message, detail, symbol) = if query.is_empty() {
        (
            "No items to show",
            "Use search to find open windows and folders.",
            Icon::Grid,
        )
    } else if searching {
        ("Searching indexed files…", "", Icon::Search)
    } else if scope == Scope::Files && query.chars().count() < 2 {
        (
            "Type at least two characters",
            "Search files and folders by name.",
            Icon::Search,
        )
    } else if scope != Scope::All {
        (
            "No matches in this category",
            "Choose All to search everywhere.",
            Icon::Search,
        )
    } else {
        (
            "No matches",
            "Try another app, window or folder name.",
            Icon::Search,
        )
    };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 128.0), Sense::hover());
    let center = rect.center().x;
    let painter = ui.painter();
    let chip = square(pos2(center, rect.top() + 33.0), 39.0);
    panel(painter, chip, RADIUS, colors().surface, colors().line);
    icon(painter, chip.center(), 21.0, symbol, colors().accent);
    text(
        painter,
        pos2(center, rect.top() + 72.0),
        Align2::CENTER_CENTER,
        message,
        15.0,
        fonts::HEADING,
        colors().text,
    );
    if !detail.is_empty() {
        clipped_text(
            painter,
            at(rect.left(), rect.top() + 86.0, rect.width(), 20.0),
            detail,
            12.0,
            fonts::REGULAR,
            colors().muted,
            Align::Center,
        );
    }
}

fn body_note(ui: &mut Ui, label: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    icon(
        ui.painter(),
        pos2(rect.left() + 8.0, rect.center().y),
        15.0,
        Icon::Search,
        colors().accent,
    );
    text(
        ui.painter(),
        rect.left_center() + vec2(21.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        12.0,
        fonts::REGULAR,
        colors().muted,
    );
}

fn row_background(painter: &Painter, rect: Rect, response: &Response, selected: bool, card: bool) {
    if selected || response.has_focus() {
        panel(painter, rect, 7.0, colors().active, colors().accent);
    } else if response.hovered() {
        panel(painter, rect, 7.0, colors().panel, colors().line);
    } else if card {
        panel(painter, rect, 7.0, colors().surface, colors().line);
    }
}

fn entry_id(entry: &Entry, data: &View<'_>) -> Option<&'static str> {
    if entry.kind == Kind::App
        && let Some(id) = data.shortcut_ids.get(&entry.path)
    {
        return Some(id);
    }
    crate::sunset::entry_id(entry)
}

fn entry_icon(painter: &Painter, center: Pos2, size: f32, entry: &Entry, data: &View<'_>) {
    let rect = square(center, size);
    if entry.kind == Kind::App && filewiz_named(&entry.label) {
        mark::paint(painter, rect, Product::FileWiz);
    } else if entry.kind == Kind::App
        && let Some(product) = product_named(&entry.label)
    {
        mark::paint(painter, rect, product);
    } else if !crate::sunset::paint_item(
        painter,
        rect,
        data.appearance.sunset_icons,
        entry.kind,
        || entry_id(entry, data),
        data.app_icons.get(&entry.path),
    ) {
        let (symbol, tint) = match entry.kind {
            Kind::App => (application_icon(&entry.label), colors().accent),
            Kind::Folder => (place_icon(&entry.label), colors().accent),
            Kind::File => (Icon::Document, colors().accent),
        };
        panel(painter, rect, 6.0, colors().bg, colors().line);
        icon(painter, center, size * 0.66, symbol, tint);
    }
}

fn task_icon(painter: &Painter, center: Pos2, size: f32, task: &Task, data: &View<'_>) {
    let rect = square(center, size);
    if filewiz_named(&task.app) {
        mark::paint(painter, rect, Product::FileWiz);
    } else if let Some(product) = product_named(&task.app) {
        mark::paint(painter, rect, product);
    } else if !crate::sunset::paint_item(
        painter,
        rect,
        data.appearance.sunset_icons,
        Kind::App,
        || task.sunset_id,
        task.package
            .as_ref()
            .and_then(|path| data.app_icons.get(path))
            .or_else(|| data.icons.get(&task.id)),
    ) {
        icon(
            painter,
            center,
            size * 0.92,
            application_icon(&task.app),
            colors().accent,
        );
    }
}

fn filewiz_named(label: &str) -> bool {
    [
        "FileWiz",
        "FileWiz Desktop",
        "filewiz-desktop",
        "shellwiz-files",
    ]
    .iter()
    .any(|name| label.eq_ignore_ascii_case(name))
}

fn product_named(name: &str) -> Option<Product> {
    Product::ALL.into_iter().find(|product| {
        name.eq_ignore_ascii_case(product.name())
            || (product == &Product::ZipWiz && name.eq_ignore_ascii_case("zipwiz-desktop"))
    })
}

fn application_icon(name: &str) -> Icon {
    let name = name.to_ascii_lowercase();
    if name.contains("terminal") || name.contains("powershell") || name.contains("code") {
        Icon::Code
    } else if name.contains("find") || name.contains("search") {
        Icon::Search
    } else if name.contains("paint") {
        Icon::Image
    } else if name.contains("calculator") {
        Icon::Table
    } else if name.contains("explorer") || name.contains("files") {
        Icon::Folder
    } else if name.contains("notepad") || name.contains("editor") {
        Icon::Text
    } else if name.contains("settings") {
        Icon::Settings
    } else if ["browser", "chrome", "edge", "firefox", "brave"]
        .iter()
        .any(|hint| name.contains(hint))
    {
        Icon::Network
    } else {
        Icon::Application
    }
}

fn place_icon(name: &str) -> Icon {
    let name = name.to_ascii_lowercase();
    if name.contains("download") {
        Icon::Extract
    } else if name.contains("document") {
        Icon::Document
    } else if name.contains("picture") {
        Icon::Image
    } else if name.contains("music") {
        Icon::Audio
    } else if name.contains("video") {
        Icon::Video
    } else if name.contains("desktop") {
        Icon::Application
    } else {
        Icon::Folder
    }
}

fn labeled_control(
    ui: &Ui,
    rect: Rect,
    id: impl Hash,
    label: &str,
    symbol: Icon,
    framed: bool,
) -> Response {
    let response = control(ui, rect, id, label);
    let painter = ui.painter();
    if framed {
        panel(
            painter,
            rect,
            7.0,
            if response.hovered() {
                colors().hover
            } else {
                colors().surface
            },
            colors().line,
        );
        focus_ring(painter, rect, &response);
    } else {
        quiet_background(painter, rect, &response);
    }
    icon(
        painter,
        pos2(rect.left() + 15.0, rect.center().y),
        16.0,
        symbol,
        colors().accent,
    );
    text(
        painter,
        rect.left_center() + vec2(28.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        12.0,
        fonts::LABEL,
        colors().text,
    );
    response
}

fn icon_control(
    ui: &Ui,
    rect: Rect,
    id: impl Hash,
    label: &str,
    symbol: Icon,
    color: Color32,
) -> Response {
    let response = control(ui, rect, id, label);
    quiet_background(ui.painter(), rect, &response);
    icon(
        ui.painter(),
        rect.center(),
        17.0,
        symbol,
        if response.hovered() {
            colors().text
        } else {
            color
        },
    );
    response.on_hover_text(label)
}

fn control(ui: &Ui, rect: Rect, id: impl Hash, label: &str) -> Response {
    control_with_sense(ui, rect, id, label, Sense::click())
}

fn control_with_sense(ui: &Ui, rect: Rect, id: impl Hash, label: &str, sense: Sense) -> Response {
    let response = ui.interact(rect, ui.make_persistent_id(id), sense);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    response
}

fn quiet_background(painter: &Painter, rect: Rect, response: &Response) {
    let shown = hover(response);
    if shown > 0.0 {
        painter.rect_filled(rect, 6.0, colors().panel.gamma_multiply(shown));
    }
    focus_ring(painter, rect, response);
}

/// How far the highlight under the pointer has come in, from 0 to 1.
fn hover(response: &Response) -> f32 {
    response
        .ctx
        .animate_bool(response.id.with("hover"), response.hovered())
}

fn focus_ring(painter: &Painter, rect: Rect, response: &Response) {
    if response.has_focus() {
        painter.rect_stroke(
            rect,
            7.0,
            Stroke::new(1.0_f32, colors().accent),
            StrokeKind::Inside,
        );
    }
}

fn text(
    painter: &Painter,
    position: Pos2,
    align: Align2,
    value: &str,
    size: f32,
    weight: f32,
    color: Color32,
) {
    painter.text(
        position,
        align,
        value,
        fonts::font(painter.ctx(), size, weight),
        color,
    );
}

fn clipped_text(
    painter: &Painter,
    rect: Rect,
    value: &str,
    size: f32,
    weight: f32,
    color: Color32,
    align: Align,
) {
    if rect.width() <= 0.0 {
        return;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(
        value.to_owned(),
        fonts::font(painter.ctx(), size, weight),
        color,
    );
    job.wrap.max_width = rect.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = painter.layout_job(job);
    let x = if align == Align::Center {
        rect.center().x - galley.size().x * 0.5
    } else {
        rect.left()
    };
    let origin = pos2(x, rect.center().y - galley.size().y * 0.5);
    painter.with_clip_rect(rect).galley(origin, galley, color);
}

fn panel(painter: &Painter, rect: Rect, radius: f32, fill: Color32, outline: Color32) {
    painter.rect(
        rect,
        radius,
        fill,
        Stroke::new(1.0_f32, outline),
        StrokeKind::Inside,
    );
}

fn icon(painter: &Painter, center: Pos2, size: f32, symbol: Icon, color: Color32) {
    icons::paint(painter, square(center, size), symbol, color, color);
}

fn rule(painter: &Painter, x: f32, top: f32, bottom: f32) {
    painter.line_segment(
        [pos2(x, top), pos2(x, bottom)],
        Stroke::new(1.0_f32, colors().line),
    );
}

fn square(center: Pos2, size: f32) -> Rect {
    Rect::from_center_size(center, Vec2::splat(size))
}

fn at(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrow_navigation_starts_and_wraps_at_either_end() {
        assert_eq!(move_selection(None, 4, 0, false), None);
        assert_eq!(move_selection(None, 4, 0, true), Some(0));
        assert_eq!(move_selection(None, 4, 1, false), Some(0));
        assert_eq!(move_selection(None, 4, -1, false), Some(3));
        assert_eq!(move_selection(Some(0), 4, -1, true), Some(3));
        assert_eq!(move_selection(Some(3), 4, 1, true), Some(0));
        assert_eq!(move_selection(Some(7), 2, 0, true), Some(1));
        assert_eq!(move_selection(Some(0), 0, 1, true), None);
    }

    #[test]
    fn search_ranks_apps_and_excludes_files_from_the_previous_query() {
        fn entry(label: &str, kind: Kind) -> Entry {
            Entry {
                label: label.to_owned(),
                path: label.into(),
                kind,
            }
        }
        let apps = [
            entry("Toolkit App", Kind::App),
            entry("App Catalog", Kind::App),
            entry("App", Kind::App),
        ];
        let places = [entry("Applications", Kind::Folder)];
        let files = [entry("App.txt", Kind::File)];
        let tasks = [Task {
            id: 1,
            pid: 1,
            title: "App panel".to_owned(),
            app: "Toolkit".to_owned(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: false,
        }];
        let data = View {
            taskbar_pins: None,
            apps: &apps,
            places: &places,
            pins: &[],
            files: &files,
            tasks: &tasks,
            active: 0,
            icons: &std::collections::HashMap::new(),
            app_icons: &std::collections::HashMap::new(),
            shortcut_ids: &std::collections::HashMap::new(),
            hotkey: "",
            clock: "",
            date: "",
            panel: Panel::Start,
            session: false,
            shared: false,
            status: None,
            searching: false,
            file_search: true,
            appearance: Appearance::default(),
        };
        let groups = menu_groups(&data, false, "APP", false, Scope::All);
        let headings: Vec<_> = groups.iter().map(|group| group.label).collect();
        assert_eq!(headings, ["Apps", "Open windows", "Places"]);
        let order: Vec<_> = groups[0]
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Entry(entry) => Some(entry.label.as_str()),
                MenuItem::Task(_) => None,
            })
            .collect();
        assert_eq!(order, ["App", "App Catalog", "Toolkit App"]);
        let groups = menu_groups(&data, false, "APP", true, Scope::All);
        assert_eq!(
            groups.last().map(|group| group.label),
            Some("Files and folders")
        );
        assert_eq!(
            menu_groups(&data, true, "", true, Scope::All)[0].label,
            "All apps"
        );
        for (scope, label) in [
            (Scope::Apps, "Apps"),
            (Scope::Places, "Places"),
            (Scope::Windows, "Open windows"),
            (Scope::Files, "Files and folders"),
        ] {
            let groups = menu_groups(&data, false, "APP", true, scope);
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].label, label);
        }
        assert!(menu_groups(&data, false, "APP", false, Scope::Files).is_empty());
    }

    #[test]
    fn app_matching_accepts_initials_and_one_edit_without_outranking_exact_names() {
        for initials in ["vsc", "vs code", "visual sc"] {
            assert_eq!(
                SearchQuery::new(initials).rank("Visual Studio Code", true),
                Some(MatchRank::Initials)
            );
        }
        for typo in ["sapcewiz", "spacewz", "spocewiz", "spacewiiz"] {
            assert_eq!(
                SearchQuery::new(typo).rank("SpaceWiz", true),
                Some(MatchRank::Typo)
            );
        }
        assert_eq!(
            SearchQuery::new("spacewiz").rank("SpaceWiz", true),
            Some(MatchRank::Exact)
        );
        assert_eq!(
            SearchQuery::new("space").rank("SpaceWiz", true),
            Some(MatchRank::Prefix)
        );
        assert_eq!(SearchQuery::new("spacwz").rank("SpaceWiz", true), None);
        assert_eq!(SearchQuery::new("wzi").rank("Wiz", true), None);
    }

    #[test]
    fn explorer_queries_find_filewiz() {
        let apps = [Entry {
            label: "FileWiz".into(),
            path: r"C:\Windows\explorer.exe".into(),
            kind: Kind::App,
        }];
        for text in [
            "FileWiz",
            "Files",
            "file explorer",
            "windows explorer",
            "explorer.exe",
        ] {
            assert_eq!(
                matching("Apps", &apps, &[], &SearchQuery::new(text))
                    .items
                    .len(),
                1
            );
        }
    }

    #[test]
    fn ranking_prefers_pinned_apps_for_equal_wiz_matches() {
        let apps = ["FindWiz", "SearchWiz", "SpaceWiz"].map(|label| Entry {
            label: label.into(),
            path: format!("{label}.exe").into(),
            kind: Kind::App,
        });
        let pins = [apps[1].clone(), apps[2].clone()];
        let group = matching("Apps", &apps, &pins, &SearchQuery::new("wiz"));
        let labels: Vec<_> = group
            .items
            .iter()
            .filter_map(|item| match item {
                MenuItem::Entry(entry) => Some(entry.label.as_str()),
                MenuItem::Task(_) => None,
            })
            .collect();
        assert_eq!(labels, ["SearchWiz", "SpaceWiz", "FindWiz"]);
    }

    #[test]
    fn shortened_file_location_keeps_the_drive_and_nearest_folders() {
        let directory = r"C:\Users\Example\Documents\ShellWiz";
        assert_eq!(
            elide_path(directory, |text| text.chars().count() <= 24),
            r"C:\…\Documents\ShellWiz"
        );
        assert_eq!(
            elide_path(directory, |text| text.chars().count() <= 48),
            directory
        );
    }

    #[test]
    fn taskbar_appearance_compacts_the_strip_and_supports_all_search_styles() {
        let surface = at(0.0, 0.0, 650.0, 48.0);
        let appearance = Appearance {
            left: false,
            search: SearchStyle::Box,
            ..Appearance::default()
        };
        let centered = taskbar_layout(surface, 420.0, appearance, 3);
        assert!(centered.start.left() > 8.0);
        assert_eq!(centered.search.unwrap().width(), 104.0);

        let left = Appearance {
            left: true,
            ..appearance
        };
        let boxed = taskbar_layout(surface, 420.0, left, 6);
        assert_eq!(boxed.start.left(), 8.0);
        assert!(boxed.apps.right() <= 420.0);
        let icon = taskbar_layout(
            surface,
            420.0,
            Appearance {
                search: SearchStyle::Icon,
                ..left
            },
            6,
        );
        assert_eq!(icon.search.unwrap().width(), 37.0);
        let hidden = taskbar_layout(
            surface,
            420.0,
            Appearance {
                search: SearchStyle::Hidden,
                ..left
            },
            6,
        );
        assert!(hidden.search.is_none());
        assert_eq!(hidden.apps.left(), hidden.start.right() + 4.0);
    }

    #[test]
    fn compact_centered_strip_uses_spare_space_before_scrolling() {
        let surface = at(0., 0., 820., 48.);
        let layout = taskbar_layout(surface, 607., Appearance::default(), 6);
        assert!(layout.apps.width() >= 6. * TASK_PITCH);
        assert_eq!(layout.apps.right(), 607.);
        assert!(layout.start.left() >= 8.);
        let sparse = taskbar_layout(surface, 607., Appearance::default(), 2);
        assert_eq!(
            (sparse.start.left() + sparse.apps.right()) * 0.5,
            surface.center().x
        );
    }

    #[test]
    fn taskbar_tray_keeps_full_clock_width_and_distinct_hit_targets() {
        let context = egui::Context::default();
        wiz_ui::configure_product_local(&context, Product::CoreWiz);
        let _ = context.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter();
            let time = "11:59 AM";
            let date = "Wed, 30 Sep";
            let clock_width = taskbar_clock_width(painter, time, Some(date));
            let time_width = painter
                .layout_no_wrap(
                    time.to_owned(),
                    fonts::font(ui.ctx(), 14.0, fonts::LABEL),
                    colors().text,
                )
                .size()
                .x;
            let date_width = painter
                .layout_no_wrap(
                    date.to_owned(),
                    fonts::font(ui.ctx(), 10.5, fonts::REGULAR),
                    colors().text,
                )
                .size()
                .x;
            assert!(clock_width >= time_width.max(date_width) + 18.0);

            for width in [440.0, 650.0] {
                let surface = at(0.0, 0.0, width, 48.0);
                let right = taskbar_right(surface, clock_width, 88.0);
                let controls = [
                    right.shortcuts,
                    right.status,
                    right.clock,
                    right.notifications,
                    right.desktop,
                ];
                assert!(controls.iter().all(|rect| surface.contains_rect(*rect)));
                assert!(
                    controls
                        .windows(2)
                        .all(|pair| pair[0].right() < pair[1].left())
                );
                let left = taskbar_layout(
                    surface,
                    right.shortcuts.left() - 8.0,
                    Appearance::default(),
                    6,
                );
                assert!(left.start.right() < right.shortcuts.left());
                assert!(left.apps.right() < right.shortcuts.left());
            }
        });
    }

    #[test]
    fn taskbar_combines_app_aliases_and_cycles_through_windows() {
        let pins = [
            Entry {
                label: "ZipWiz".into(),
                path: "zipwiz-desktop.exe".into(),
                kind: Kind::App,
            },
            Entry {
                label: "FileWiz".into(),
                path: "explorer.exe".into(),
                kind: Kind::App,
            },
            Entry {
                label: "Notepad".into(),
                path: "notepad.exe".into(),
                kind: Kind::App,
            },
        ];
        let tasks = [
            Task {
                id: 1,
                pid: 1,
                title: "First archive".into(),
                app: "zipwiz-desktop".into(),
                package: None,
                sunset_id: None,
                icon: None,
                minimized: false,
            },
            Task {
                id: 2,
                pid: 1,
                title: "Second archive".into(),
                app: "ZipWiz".into(),
                package: None,
                sunset_id: None,
                icon: None,
                minimized: true,
            },
            Task {
                id: 3,
                pid: 1,
                title: "FileWiz".into(),
                app: "FileWiz".into(),
                package: None,
                sunset_id: None,
                icon: None,
                minimized: false,
            },
            Task {
                id: 4,
                pid: 1,
                title: "Files".into(),
                app: "Explorer".into(),
                package: None,
                sunset_id: None,
                icon: None,
                minimized: false,
            },
        ];
        let data = View {
            taskbar_pins: None,
            apps: &[],
            places: &[],
            pins: &pins,
            files: &[],
            tasks: &tasks,
            active: 0,
            icons: &std::collections::HashMap::new(),
            app_icons: &std::collections::HashMap::new(),
            shortcut_ids: &std::collections::HashMap::new(),
            hotkey: "",
            clock: "",
            date: "",
            panel: Panel::Closed,
            session: false,
            shared: false,
            status: None,
            searching: false,
            file_search: false,
            appearance: Appearance {
                show_pins: true,
                ..Appearance::default()
            },
        };
        let groups = bar_apps(&data);
        assert_eq!(groups.len(), 4);
        assert_eq!(groups[0].windows.len(), 2);
        assert_eq!(
            groups[0].window_to_activate(0).map(|window| window.id),
            Some(1)
        );
        assert_eq!(
            groups[0].window_to_activate(1).map(|window| window.id),
            Some(2)
        );
        assert_eq!(groups[1].windows[0].id, 3);
        assert_eq!(groups[2].pin.unwrap().label, "Notepad");
        assert_eq!(groups[3].windows[0].id, 4);

        let hidden_pins = View {
            appearance: Appearance {
                show_pins: false,
                ..data.appearance
            },
            ..data
        };
        let groups = bar_apps(&hidden_pins);
        assert_eq!(groups.len(), 3);
        assert!(groups.iter().all(|group| !group.windows.is_empty()));
        assert_eq!(groups[1].pin.unwrap().label, "FileWiz");
    }
}
