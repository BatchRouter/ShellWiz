//! The taskbar: where its parts go and how they look.
use super::*;
use crate::model::BarSize;

impl Surfaces {
    pub fn bar(
        &mut self,
        ui: &mut Ui,
        data: &View<'_>,
        tray: &mut crate::tray::Tray,
        picker: Option<&mut WindowPicker>,
    ) -> Option<Action> {
        badges::start(ui.ctx());
        let battery_text = data.appearance.battery_text;
        let indicator_width = tray.indicator_width(ui.ctx(), battery_text);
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
        self.hovered_group = None;
        crate::bar_size::choose(data.appearance.bar_size);
        let measures = data.appearance.bar_size.measures();
        #[cfg(target_os = "linux")]
        crate::bars::follow_windows(data.appearance.bar_own_windows);
        let apps = bar_apps(data);
        let asked = self.asked_by_number(ui.ctx(), &apps, data.active);
        let (surface, gone) = self.slid(ui, data);
        if gone {
            backdrop(ui, surface);
            return asked;
        }
        // A low bar has one line for the clock, and the date is in its tooltip.
        let face = crate::clock::face(ui.ctx(), data.clock, data.date, &data.appearance);
        let dated = data.appearance.show_date && !face.date.is_empty();
        let show_date = dated && data.appearance.bar_size != BarSize::Compact;
        let clock_width = taskbar_clock_width(
            ui.painter(),
            &face.widest_time(),
            show_date.then_some(face.date.as_str()),
        ) + face.other_width(ui.painter(), show_date);
        let right = taskbar_right(surface, clock_width, indicator_width);
        let background = ui.interact(
            surface,
            ui.make_persistent_id("taskbar_background"),
            Sense::CLICK,
        );
        backdrop(ui, surface);
        let around = crate::tray_apps::Around {
            arrow: right.shortcuts,
            surface,
            open: data.panel == Panel::TrayApps,
            panel_closed: data.panel == Panel::Closed,
            active: data.active,
            sunset: data.appearance.sunset_icons,
        };
        let (tray_icons, tray_asked) = self.shelf.begin(ui, around);
        let meters = self.meters.begin(ui.ctx(), &data.appearance);
        #[cfg(target_os = "linux")]
        let signs = crate::tray::signs::width(ui.ctx(), &data.appearance);
        #[cfg(not(target_os = "linux"))]
        let signs = 0.0;
        let painter = ui.painter();
        let row_right = right.shortcuts.left() - 8.0 - tray_icons - meters - signs;
        let room = taskbar_layout_for(surface, row_right, data.appearance, f32::MAX);
        let (mut buttons, widths) = names::buttons(
            &apps,
            data.appearance.group_windows,
            room.apps.width(),
            measures.pitch,
        );
        if crate::bar_keys::shown() {
            names::number(&mut buttons, crate::bar_keys::ours());
        }
        let taken: f32 = widths.iter().sum();
        let layout = taskbar_layout_for(surface, row_right, data.appearance, taken);
        let context = ui.ctx().clone();
        self.moves.update(&context, &buttons, &widths);
        let app_widths = names::app_widths(&buttons, &widths);
        let moved = self.drag_apps(ui, data, surface, &apps, &app_widths);
        let mut action = background.secondary_clicked().then_some(Action::Settings);
        if let Some(start) = layout.start {
            let shift = moves::slide(&context, "start", surface, start.left());
            let response = control(ui, start, "start", "Start");
            let shown = start.translate(vec2(shift, 0.0));
            tray_background(painter, shown, &response, data.panel == Panel::Start);
            let mark = square(shown.center(), measures.start_mark);
            start_mark(painter, mark, data.appearance.start_mark);
            if response.secondary_clicked() {
                action = Some(Action::Settings);
            } else if response.clicked() {
                action = Some(Action::Toggle);
            }
            response.on_hover_text(shortcut_label("Start", data.hotkey));
        }
        if layout.search.is_some_and(|rect| {
            let shift = moves::slide(&context, "search", surface, rect.left());
            taskbar_search(ui, rect, shift, data.hotkey).clicked()
        }) {
            action = Some(Action::Toggle);
        }

        let app_strip = layout.apps;
        let strip_shift = moves::slide(&context, "apps", surface, app_strip.left());
        if app_strip.width() > 0.0 && !apps.is_empty() {
            let whole = ui.clip_rect();
            let fits = taken <= app_strip.width() + 0.5;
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
                                if fits {
                                    // Icons on their way may be next to the row.
                                    ui.set_clip_rect(whole);
                                }
                                let mut lifted = Vec::new();
                                for (index, app) in buttons.iter().enumerate() {
                                    let (slot, _) = ui.allocate_exact_size(
                                        vec2(widths[index], measures.button),
                                        Sense::hover(),
                                    );
                                    if let Some(picker) = picker.as_deref_mut()
                                        && picker.key() == app.key
                                    {
                                        picker.follow(slot, app_strip);
                                    }
                                    let slot = slot.shrink2(vec2(1.0, 0.0));
                                    let look = self.moves.look(&context, index, strip_shift);
                                    // The one in the hand is drawn over the others.
                                    if look.lifted {
                                        lifted.push((slot, app, look));
                                    } else {
                                        action = self.app(ui, slot, app, data, look).or(action);
                                    }
                                }
                                for (slot, app, look) in lifted {
                                    action = self.app(ui, slot, app, data, look).or(action);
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
        action = asked.or(moved).or(tray_asked).or(action);
        self.shelf.show(ui, around);
        #[cfg(target_os = "linux")]
        {
            let end = right.shortcuts.left() - 4.0 - tray_icons;
            let y = right.shortcuts.center().y;
            let open = data.panel == Panel::Signs;
            action = crate::tray::signs::show(ui, &data.appearance, end, y, open).or(action);
        }
        let meters_right = right.shortcuts.left() - 4.0 - tray_icons - signs;
        if self
            .meters
            .show(ui, meters_right, right.shortcuts.center().y)
        {
            action = Some(Action::TaskManager);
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
        let width = if count == 3 {
            crate::tray::SIGN
        } else {
            right.status.width() / 2.0
        };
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
            // The last one has the battery and its text.
            let own = if i + 1 == count && count == 3 {
                right.status.width() - 2.0 * width
            } else {
                width
            };
            let rect = at(
                right.status.left() + width * i as f32,
                right.status.top(),
                own,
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
        face.paint(painter, clock, show_date);
        let tip = if dated && !show_date {
            format!("{}\nCalendar", face.date)
        } else {
            "Calendar".to_owned()
        };
        if calendar.on_hover_text(tip).clicked() {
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
}

impl Surfaces {
    /// What Super and a number asked for since the last frame.
    fn asked_by_number(
        &mut self,
        ctx: &egui::Context,
        apps: &[BarApp<'_>],
        active: isize,
    ) -> Option<Action> {
        let app = apps.get(crate::bar_keys::take()?)?;
        let action = names::chosen(app, active);
        if matches!(action, Some(Action::Launch(_))) {
            self.moves.start(ctx, &app.key);
        }
        action
    }

    fn drag_apps(
        &mut self,
        ui: &Ui,
        data: &View<'_>,
        surface: Rect,
        apps: &[BarApp<'_>],
        widths: &[f32],
    ) -> Option<Action> {
        let held = self.moves.drag.moving();
        let hand = ui.input_mut(|input| drag::Hand {
            pointer: input.pointer.latest_pos(),
            down: input.pointer.primary_down(),
            escape: held && input.consume_key(Modifiers::NONE, Key::Escape),
            top: surface.top(),
        });
        // Pinned apps come first on the bar.
        let pins: Vec<&str> = apps
            .iter()
            .take_while(|app| app.pin.is_some())
            .map(|app| app.key.as_str())
            .collect();
        let action = self.moves.drag.update(hand, &pins, widths);
        self.moves.drag.borrow_keys(ui.ctx(), held, data.active);
        action
    }

    fn app(
        &mut self,
        ui: &Ui,
        slot: Rect,
        app: &BarApp<'_>,
        data: &View<'_>,
        look: moves::Look,
    ) -> Option<Action> {
        let pressed = bar_app(
            ui,
            slot,
            app,
            data,
            look,
            &mut self.moves,
            &mut self.hovered_group,
        );
        if matches!(pressed, Some(Action::Launch(_))) {
            self.moves.start(ui.ctx(), &app.key);
        }
        pressed
    }
}

/// The bar without anything on it, which is all that a hidden one shows.
fn backdrop(ui: &Ui, surface: Rect) {
    let painter = ui.painter();
    painter.rect_filled(surface, 0.0, colors().bg);
    crate::rainbow::paint(ui, surface);
    painter.hline(
        surface.x_range(),
        surface.top() + 0.5,
        Stroke::new(1.0_f32, colors().line),
    );
}

pub(super) struct TaskbarRight {
    pub(super) shortcuts: Rect,
    pub(super) status: Rect,
    pub(super) clock: Rect,
    pub(super) notifications: Rect,
    pub(super) desktop: Rect,
}

pub(super) fn taskbar_right(surface: Rect, clock_width: f32, indicator_width: f32) -> TaskbarRight {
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

pub(super) fn taskbar_clock_width(painter: &Painter, clock: &str, date: Option<&str>) -> f32 {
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

pub(super) struct TaskbarLayout {
    pub(super) start: Option<Rect>,
    pub(super) search: Option<Rect>,
    pub(super) apps: Rect,
}

/// The row with `app_count` apps that have only their icons.
#[cfg(test)]
pub(super) fn taskbar_layout(
    surface: Rect,
    row_right: f32,
    appearance: Appearance,
    app_count: usize,
) -> TaskbarLayout {
    let apps = app_count as f32 * appearance.bar_size.measures().pitch;
    taskbar_layout_for(surface, row_right, appearance, apps)
}

/// The row from Start to the last app, when the apps take `apps_width`.
pub(super) fn taskbar_layout_for(
    surface: Rect,
    row_right: f32,
    appearance: Appearance,
    apps_width: f32,
) -> TaskbarLayout {
    let measures = appearance.bar_size.measures();
    let row_left = surface.left() + 8.0;
    let row_available = (row_right - row_left).max(0.0);
    let (start_width, start_room) = if appearance.start_button {
        (measures.button + 2.0, measures.button + 6.0)
    } else {
        (0.0, 0.0)
    };
    let preferred_search_width: f32 = match appearance.search {
        SearchStyle::Box if surface.width() >= 710.0 => 152.0,
        SearchStyle::Box if surface.width() >= 485.0 => 104.0,
        SearchStyle::Box | SearchStyle::Icon => 37.0,
        SearchStyle::Hidden => 0.0,
    };
    let search_width = preferred_search_width.min((row_available - start_room - 4.0).max(0.0));
    let search_width = if search_width >= 25.0 {
        search_width
    } else {
        0.0
    };
    let controls = start_room
        + if search_width > 0.0 {
            search_width + 4.0
        } else {
            0.0
        };
    let desired = controls + apps_width;
    let center = surface.center();
    // Start centered. As the strip fills, spend the empty space on the left
    // before introducing a scrollbar or hiding any running apps.
    let row_width = desired.min(row_available);
    let x = if appearance.left {
        row_left
    } else {
        (center.x - row_width * 0.5).clamp(row_left, (row_right - row_width).max(row_left))
    };
    let row_top = center.y - measures.button * 0.5;
    let start = (start_width > 0.0).then(|| at(x, row_top, start_width, measures.button));
    let search_top = center.y - measures.search * 0.5;
    let search =
        (search_width > 0.0).then(|| at(x + start_room, search_top, search_width, measures.search));
    let apps_left = x + controls;
    let apps = at(
        apps_left,
        row_top,
        (row_width - controls).max(0.0),
        measures.button + 3.0,
    );
    TaskbarLayout {
        start,
        search,
        apps,
    }
}

fn taskbar_search(ui: &Ui, rect: Rect, shift: f32, shortcut: &str) -> Response {
    let response = control(ui, rect, "search_toggle", "Search");
    let rect = rect.translate(vec2(shift, 0.0));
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

fn shortcut_label(label: &str, hotkey: &str) -> String {
    if hotkey.is_empty() {
        label.to_owned()
    } else {
        format!("{label} ({hotkey})")
    }
}
