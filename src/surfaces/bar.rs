//! The taskbar: how its parts look. `bar_layout` says where they go.
use super::*;
use crate::model::{BarSize, BatteryText, HideBar};
#[path = "keys_button.rs"]
mod keys_button;
pub(super) use bar_layout::{taskbar_clock_width, taskbar_layout_for, taskbar_right};

impl Surfaces {
    pub fn bar(
        &mut self,
        ui: &mut Ui,
        data: &View<'_>,
        tray: &mut crate::tray::Tray,
        picker: Option<&mut WindowPicker>,
    ) -> Option<Action> {
        badges::start(ui.ctx());
        // A column has no room for words beside the battery.
        let battery_text = if Dock::of(&data.appearance).vertical() {
            BatteryText::None
        } else {
            data.appearance.battery_text
        };
        let indicator_width = tray.indicator_width(ui.ctx(), battery_text);
        self.bar_with_indicators(ui, data, indicator_width, picker, |ui, rect| {
            tray.indicators(ui, rect)
        })
    }

    pub(crate) fn bar_with_indicators(
        &mut self,
        ui: &mut Ui,
        data: &View<'_>,
        indicator_length: f32,
        mut picker: Option<&mut WindowPicker>,
        indicators: impl FnOnce(&mut Ui, Rect) -> String,
    ) -> Option<Action> {
        self.hovered_group = None;
        let dock = Dock::of(&data.appearance);
        crate::bar_edge::choose(dock);
        let measures = data.appearance.bar_size.measures();
        // A finger needs a higher button than the smaller bars have.
        let button = if crate::sizes::touch(ui.ctx()) {
            measures.button.max(crate::sizes::TOUCH_TARGET)
        } else {
            measures.button
        };
        #[cfg(target_os = "linux")]
        crate::bars::follow_windows(data.appearance.bar_own_windows);
        let apps = bar_apps(data);
        let asked = self.asked_by_number(ui.ctx(), &apps, data.active);
        let (slid, gone) = self.slid(ui, data);
        let band = ui.max_rect();
        let out = dock.out() * slid;
        let frees = slide::hide_mode(data) != HideBar::Never;
        if gone {
            crate::bar_hide::drawn(slid, self.length, frees);
            backdrop(ui, self.bar_rect(band, dock).translate(out), dock);
            return asked;
        }
        // A low bar has one line for the clock, and the date is in its tooltip.
        let face = crate::clock::face(ui.ctx(), data.clock, data.date, &data.appearance);
        let dated = data.appearance.show_date && !face.date.is_empty();
        let show_date = dated && data.appearance.bar_size != BarSize::Compact;
        let column = dock.vertical().then(|| {
            let room = dock.thickness() - 6.0;
            column::clock(ui.painter(), &face, room, show_date)
        });
        let clock_length = column.as_ref().map_or_else(
            || {
                let date = show_date.then_some(face.date.as_str());
                taskbar_clock_width(ui.painter(), &face.widest_time(), date)
                    + face.other_width(ui.painter(), show_date)
                    + face.timer_width(ui.painter())
            },
            |column| column.height(ui.painter()),
        );
        // As long as this screen lets a bar be. A floating one is often less.
        let longest = dock.bar(band, f32::MAX).translate(out);
        let wide = dock.length(longest);
        let around = |surface: Rect, arrow: Rect| crate::tray_apps::Around {
            arrow,
            surface,
            vertical: dock.vertical(),
            open: data.panel == Panel::TrayApps,
            panel_closed: data.panel == Panel::Closed,
            active: data.active,
            sunset: data.appearance.sunset_icons,
        };
        let right = taskbar_right(dock, longest, clock_length, indicator_length);
        let (tray_icons, tray_asked) = self.shelf.begin(ui, around(longest, right.shortcuts));
        let meters = self.meters.begin(ui.ctx(), &data.appearance);
        #[cfg(target_os = "linux")]
        let signs = crate::tray::signs::width(ui.ctx(), &data.appearance);
        #[cfg(not(target_os = "linux"))]
        let signs = 0.0;
        let keys = if data.appearance.keys_button {
            keys_button::LENGTH
        } else {
            0.0
        };
        let extras = 8.0 + tray_icons + meters + signs + keys;
        let row_end = dock.start(right.shortcuts) - extras;
        let room = taskbar_layout_for(longest, row_end, data.appearance, f32::MAX, wide);
        let (mut buttons, widths) = names::buttons(
            &apps,
            data.appearance.group_windows,
            dock.length(room.apps),
            measures.pitch * crate::sizes::room(ui.ctx()),
            dock.vertical(),
        );
        if crate::bar_keys::shown() {
            names::number(&mut buttons, crate::bar_keys::ours());
        }
        let taken: f32 = widths.iter().sum();
        // What a floating bar has to be to hold all of this.
        let tail = dock.end(longest) - row_end;
        let length = (8.0 + room.controls + taken + 8.0 + tail).ceil();
        if dock.floating && self.length != length {
            self.length = length;
            ui.ctx().request_repaint();
        }
        crate::bar_hide::drawn(slid, length, frees);
        let surface = dock.bar(band, length).translate(out);
        let right = taskbar_right(dock, surface, clock_length, indicator_length);
        let row_end = dock.start(right.shortcuts) - extras;
        let background = ui.interact(
            surface,
            ui.make_persistent_id("taskbar_background"),
            Sense::CLICK,
        );
        backdrop(ui, surface, dock);
        let around = around(surface, right.shortcuts);
        let painter = ui.painter();
        let layout = taskbar_layout_for(surface, row_end, data.appearance, taken, wide);
        let context = ui.ctx().clone();
        self.moves.update(&context, &buttons, &widths);
        let app_widths = names::app_widths(&buttons, &widths);
        let moved = self.drag_apps(ui, data, surface, &apps, &app_widths);
        let mut action = background.secondary_clicked().then_some(Action::Settings);
        let slide = |name: &str, rect: Rect| {
            let x = dock.start(rect);
            dock.way(moves::slide(&context, name, dock.length(surface), x))
        };
        if let Some(start) = layout.start {
            let shift = slide("start", start);
            let response = control(ui, start, "start", "Start");
            if std::mem::take(&mut self.take_keys) {
                response.request_focus();
            }
            let shown = start.translate(shift);
            tray_background(painter, shown, &response, data.panel == Panel::Start);
            let mark = square(shown.center(), measures.start_mark);
            start_mark(painter, mark, data.appearance.start_mark);
            if response.secondary_clicked() {
                action = Some(Action::Settings);
            } else if response.clicked() {
                action = Some(Action::Toggle);
            }
            dock.tip(response, shortcut_label("Start", data.hotkey));
        }
        if let Some(rect) = layout.search {
            let response = taskbar_search(ui, rect, slide("search", rect));
            if dock
                .tip(response, shortcut_label("Search", data.hotkey))
                .clicked()
            {
                action = Some(Action::Toggle);
            }
        }

        let app_strip = layout.apps;
        let strip_shift = slide("apps", app_strip);
        let strip_shift = strip_shift.x + strip_shift.y;
        let strip_length = dock.length(app_strip);
        if strip_length > 0.0 && !apps.is_empty() {
            let whole = ui.clip_rect();
            let fits = taken <= strip_length + 0.5;
            let row = |ui: &mut Ui| {
                let mut action = None;
                if fits {
                    // Icons on their way may be next to the row.
                    ui.set_clip_rect(whole);
                }
                let mut lifted = Vec::new();
                for (index, app) in buttons.iter().enumerate() {
                    let size = if dock.vertical() {
                        vec2(button, widths[index])
                    } else {
                        vec2(widths[index], button)
                    };
                    let (slot, _) = ui.allocate_exact_size(size, Sense::hover());
                    if let Some(picker) = picker.as_deref_mut()
                        && picker.key() == app.key
                    {
                        picker.follow(slot, app_strip, dock);
                    }
                    let slot = slot.shrink2(dock.way(1.0));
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
            };
            let selected = ui
                .scope_builder(egui::UiBuilder::new().max_rect(app_strip), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(app_strip));
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    if dock.vertical() {
                        egui::ScrollArea::vertical()
                            .id_salt("app_strip")
                            .max_height(strip_length)
                            .auto_shrink([true, false])
                            .show(ui, |ui| ui.vertical(row).inner)
                            .inner
                    } else {
                        egui::ScrollArea::horizontal()
                            .id_salt("app_strip")
                            .max_width(strip_length)
                            .auto_shrink([false, true])
                            .show(ui, |ui| ui.horizontal(row).inner)
                            .inner
                    }
                })
                .inner;
            action = selected.or(action);
        }
        action = asked.or(moved).or(tray_asked).or(action);
        self.shelf.show(ui, around);
        let middle = right.shortcuts.center();
        let across = if dock.vertical() { middle.x } else { middle.y };
        let tray_start = dock.start(right.shortcuts) - 4.0 - tray_icons;
        #[cfg(target_os = "linux")]
        {
            let open = data.panel == Panel::Signs;
            let look = &data.appearance;
            action = crate::tray::signs::show(ui, look, tray_start, across, open).or(action);
        }
        if self.meters.show(ui, dock, tray_start - signs, across) {
            action = Some(Action::TaskManager);
        }
        if keys > 0.0 {
            let end = tray_start - signs - meters;
            action = keys_button::show(ui, dock, end, across).or(action);
        }

        let shortcuts = control(ui, right.shortcuts, "shortcuts", "Tray apps and services");
        let tip = "Tray apps and services\nRight-click for desktop shortcuts";
        let shortcuts = dock.tip(shortcuts, tip);
        let shortcuts_open = matches!(data.panel, Panel::Shortcuts | Panel::TrayApps);
        let painter = ui.painter();
        tray_background(painter, right.shortcuts, &shortcuts, shortcuts_open);
        tray_caret(painter, right.shortcuts.center(), shortcuts_open, dock);
        if shortcuts.clicked() {
            action = Some(Action::TrayApps);
        } else if shortcuts.secondary_clicked() {
            action = Some(Action::Shortcuts);
        }

        let status_length = dock.length(right.status);
        let count = if status_length > 70.0 { 3 } else { 2 };
        let each = if count == 3 {
            crate::tray::SIGN
        } else {
            status_length / 2.0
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
                status_length - 2.0 * each
            } else {
                each
            };
            let from = dock.start(right.status) + each * i as f32;
            let across = if dock.vertical() {
                right.status.width()
            } else {
                right.status.height()
            };
            let rect = dock.part(right.status, from, own, 0.0, across);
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
        for (at, name) in status_names(&status_tip) {
            if at < count {
                let id = ui.make_persistent_id(("status", at));
                ui.ctx()
                    .accesskit_node_builder(id, |node| node.set_label(name));
            }
        }
        let hint = ui.interact(right.status, ui.id().with("status_hint"), Sense::hover());
        dock.tip(
            hint,
            format!("{status_tip}\nRight-click for quick settings"),
        );

        let clock = right.clock;
        let calendar = control(ui, clock, "calendar", "Calendar");
        if !data.date.is_empty() {
            crate::access::name(&calendar, &format!("Calendar, {}", data.date));
        }
        let painter = ui.painter();
        tray_background(painter, clock, &calendar, data.panel == Panel::Calendar);
        let short = if let Some(column) = &column {
            column.paint(painter, clock);
            dated && column.short
        } else {
            face.paint(painter, clock, show_date);
            dated && !show_date
        };
        let tip = if short {
            let other = face.other.as_ref().filter(|_| dock.vertical());
            let other = other.map_or_else(String::new, |(time, city)| format!("\n{time} {city}"));
            format!("{}{other}\nCalendar", face.date)
        } else {
            "Calendar".to_owned()
        };
        if dock.tip(calendar, tip).clicked() {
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
        if dock.tip(notices, notice_title).clicked() {
            action = Some(Action::Notifications);
        }

        let desktop = control(ui, right.desktop, "show_desktop", "Show desktop");
        if desktop.hovered() || desktop.has_focus() {
            // The end of a floating bar is round.
            painter.rect_filled(
                right.desktop,
                if dock.floating { 6 } else { 0 },
                if desktop.is_pointer_button_down_on() {
                    colors().active
                } else {
                    colors().surface
                },
            );
        }
        let sliver = right.desktop;
        if dock.vertical() {
            let level = sliver.top() + 0.5;
            let ends = sliver.left() + 8.0..=sliver.right() - 8.0;
            painter.hline(ends, level, Stroke::new(1.0_f32, colors().line));
        } else {
            rule(
                painter,
                sliver.left() + 0.5,
                sliver.top() + 8.0,
                sliver.bottom() - 8.0,
            );
        }
        focus_ring(painter, sliver, &desktop);
        if dock.tip(desktop, "Show desktop").clicked() {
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
            bar: surface,
            dock: Dock::of(&data.appearance),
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

/// What the three status buttons say, from the lines of their tooltip.
fn status_names(tip: &str) -> Vec<(usize, String)> {
    let line = |start: &str| tip.lines().find_map(|line| line.strip_prefix(start));
    let names = [
        line("Network: ").map(|value| format!("Network, {value}")),
        line("Volume: ").map(|value| format!("Audio mixer, volume {value}")),
        line("Battery: ").map(|value| format!("Quick settings, battery {value}")),
    ];
    names
        .into_iter()
        .enumerate()
        .filter_map(|(at, name)| name.map(|name| (at, name)))
        .collect()
}

/// The bar without anything on it, which is all that a hidden one shows.
fn backdrop(ui: &Ui, surface: Rect, dock: Dock) {
    let painter = ui.painter();
    let line = Stroke::new(1.0_f32, colors().line);
    if dock.floating {
        let round = crate::bar_edge::ROUNDING;
        crate::depth::fill(painter, surface, round, colors().bg);
        painter.rect_stroke(surface, round, line, StrokeKind::Inside);
        return;
    }
    crate::depth::fill(painter, surface, 0.0, colors().bg);
    if !dock.vertical() {
        crate::rainbow::paint(ui, surface);
    }
    painter.line_segment(dock.inner_edge(surface), line);
}

fn tray_background(painter: &Painter, rect: Rect, response: &Response, selected: bool) {
    if selected || response.is_pointer_button_down_on() {
        panel(painter, rect, RADIUS, colors().surface, colors().line);
        focus_ring(painter, rect, response);
    } else {
        quiet_background(painter, rect, response);
    }
}

/// Points to where the panel opens, and back once it is open.
fn tray_caret(painter: &Painter, center: Pos2, expanded: bool, dock: Dock) {
    // Toward the screen edge when open, and away from it when closed.
    let out = dock.out() * if expanded { 1.0 } else { -1.0 };
    let side = vec2(out.y.abs(), out.x.abs());
    painter.add(egui::Shape::line(
        vec![
            center - side * 4.5 - out * 2.0,
            center + out * 2.0,
            center + side * 4.5 - out * 2.0,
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

fn taskbar_search(ui: &Ui, rect: Rect, shift: Vec2) -> Response {
    let response = control(ui, rect, "search_toggle", "Search");
    let rect = rect.translate(shift);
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
    response
}

fn shortcut_label(label: &str, hotkey: &str) -> String {
    if hotkey.is_empty() {
        label.to_owned()
    } else {
        format!("{label} ({hotkey})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_buttons_say_their_values() {
        let names = status_names("Network: Home\nVolume: 40%\nBattery: 80%, charging");
        let names: Vec<_> = names.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Network, Home",
                "Audio mixer, volume 40%",
                "Quick settings, battery 80%, charging"
            ]
        );
        assert!(status_names("Network and sound").is_empty());
    }
}
