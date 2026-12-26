//! The calendar and its dates.
use super::*;
use crate::model::Appearance;
pub(super) const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// How many other cities have a clock below the calendar.
pub const CITIES: usize = 4;
/// The calendar alone, and the line of one city.
const HEIGHT: f32 = 394.0;
const CITY: f32 = 24.0;
const WEEK_ROOM: f32 = 24.0;
/// Where the events and timers begin.
const EXTRAS: f32 = 348.0;

/// The room of so many cities.
fn cities_height(count: usize) -> f32 {
    match count.min(CITIES) {
        0 => 0.0,
        count => count as f32 * CITY + 12.0,
    }
}

/// The cities that get a clock. With a context the list is read again when it
/// is old.
#[cfg(target_os = "linux")]
fn cities(look: &Appearance, ctx: Option<&Context>) -> Vec<String> {
    use crate::widgets::cities;
    let known = look.calendar_cities.then(|| match ctx {
        Some(ctx) => cities::latest(ctx),
        None => cities::peek(),
    });
    let mut list = known.flatten().unwrap_or_default();
    list.truncate(CITIES);
    list
}

/// The world clock is only there on Linux so far.
#[cfg(not(target_os = "linux"))]
fn cities(_: &Appearance, _: Option<&Context>) -> Vec<String> {
    Vec::new()
}

/// How many days of the month before are shown in the first week.
fn leading(month: Month, rules: week::Rules) -> usize {
    (month.first_weekday() + 7 - usize::from(rules.first_day)) % 7
}

impl Tray {
    pub fn calendar_height(&self, look: &Appearance) -> f32 {
        HEIGHT + cities_height(cities(look, None).len()) + self.extra_content
    }

    pub fn calendar(&mut self, ui: &mut Ui, look: &Appearance) {
        let rules = week::rules(ui.ctx());
        let cities = cities(look, Some(ui.ctx()));
        let now = shellwiz::native::local_time();
        let today = Date {
            month: Month {
                year: now.year,
                month: now.month.clamp(1, 12),
            },
            day: now.day,
        };
        let mut selected = self.calendar_selection.unwrap_or(today);
        let grid_focus = ui.make_persistent_id("tray_calendar_grid");
        let grid_focused = ui.ctx().memory_mut(|memory| {
            memory.set_focus_lock_filter(
                grid_focus,
                egui::EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    ..Default::default()
                },
            );
            memory.has_focus(grid_focus)
        });
        // In a text field below, Home belongs to the text.
        let typing = ui.ctx().text_edit_focused();
        ui.ctx().input_mut(|input| {
            if !typing && input.consume_key(Modifiers::NONE, Key::Home) {
                selected = today;
            } else if grid_focused {
                for (key, days) in [
                    (Key::ArrowLeft, -1),
                    (Key::ArrowRight, 1),
                    (Key::ArrowUp, -7),
                    (Key::ArrowDown, 7),
                ] {
                    if input.consume_key(Modifiers::NONE, key) {
                        selected = selected.shift_days(days);
                    }
                }
                if input.consume_key(Modifiers::NONE, Key::PageUp) {
                    selected = selected.shift_month(-1);
                }
                if input.consume_key(Modifiers::NONE, Key::PageDown) {
                    selected = selected.shift_month(1);
                }
            }
        });
        let surface = ui.max_rect();
        let left = surface.left() + 18.0;
        let right = surface.right() - 18.0;
        let top = surface.top();
        let footer = surface.bottom() - 42.0;
        let below = footer - cities_height(cities.len());
        draw_surface(ui.painter(), surface, footer);

        let time = format!("{:02}:{:02}", now.hour, now.minute);
        let date = format!(
            "{}, {} {}",
            [
                "Sunday",
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday"
            ][usize::from(now.weekday)],
            now.day,
            today.month.name()
        );
        text(
            ui.painter(),
            pos2(left, top + 30.0),
            Align2::LEFT_CENTER,
            time,
            27.0,
            fonts::LABEL,
            colors().text,
        );
        text(
            ui.painter(),
            pos2(left, top + 62.0),
            Align2::LEFT_CENTER,
            date,
            14.0,
            fonts::REGULAR,
            colors().muted,
        );
        ui.painter().hline(
            surface.shrink(1.0).x_range(),
            top + 82.0,
            Stroke::new(1.0_f32, colors().line),
        );

        let previous = at(right - 69.0, top + 94.0, 32.0, 30.0);
        let next = at(right - 32.0, top + 94.0, 32.0, 30.0);
        let jump = at(right - 74.0, footer + 6.0, 74.0, 29.0);
        if button(ui, previous, "tray_calendar_previous", "Previous month").clicked() {
            selected = selected.shift_month(-1);
        }
        if button(ui, next, "tray_calendar_next", "Next month").clicked() {
            selected = selected.shift_month(1);
        }
        if button(ui, jump, "tray_calendar_today", "Return to today (Home)").clicked() {
            selected = today;
        }
        chevron(ui.painter(), previous.center(), -1.0);
        chevron(ui.painter(), next.center(), 1.0);
        let month = selected.month;
        text(
            ui.painter(),
            pos2(left, top + 109.0),
            Align2::LEFT_CENTER,
            format!("{} {}", month.name(), month.year),
            15.0,
            fonts::LABEL,
            colors().text,
        );

        let weeks = if look.calendar_weeks { WEEK_ROOM } else { 0.0 };
        let cell_width = (right - left - weeks) / 7.0;
        let grid = left + weeks;
        for index in 0..7 {
            let label = WEEKDAYS[(usize::from(rules.first_day) + index) % 7];
            let x = grid + (index as f32 + 0.5) * cell_width;
            text(
                ui.painter(),
                pos2(x, top + 144.0),
                Align2::CENTER_CENTER,
                label,
                11.5,
                fonts::LABEL,
                colors().muted,
            );
        }
        let leading = leading(month, rules) as i32;
        let first_shown =
            crate::civil::days(month.year, u32::from(month.month), 1) - i64::from(leading);
        let loaded = self.events.follow(ui.ctx(), first_shown);
        if look.calendar_weeks {
            let first = week::day_number(month.year, month.month, 1) - i64::from(leading);
            for row in 0..6 {
                text(
                    ui.painter(),
                    pos2(left + 7.0, top + 172.0 + row as f32 * 31.0),
                    Align2::CENTER_CENTER,
                    week::number(first + row * 7, rules).to_string(),
                    10.5,
                    fonts::REGULAR,
                    colors().muted,
                );
            }
        }
        let days = i32::from(month.days());
        let previous_days = i32::from(month.shift(-1).days());
        let mut selected_day = selected;
        for index in 0..42 {
            let x = grid + ((index % 7) as f32 + 0.5) * cell_width;
            let y = top + 172.0 + (index / 7) as f32 * 31.0;
            let center = pos2(x, y);
            let day = index + 1 - leading;
            let (number, color) = if day < 1 {
                (day + previous_days, colors().muted)
            } else if day > days {
                (day - days, colors().muted)
            } else {
                let date = Date {
                    month,
                    day: day as u16,
                };
                let active = date == selected;
                let is_today = date == today;
                let cell = Rect::from_center_size(center, vec2(cell_width - 4.0, 28.0));
                let (id, sense) = if active {
                    (grid_focus, Sense::click())
                } else {
                    (grid_focus.with(day), Sense::CLICK)
                };
                let response = ui.interact(cell, id, sense);
                let number = first_shown + i64::from(index);
                let events = loaded.events.iter().filter(|event| event.on(number));
                let mut label = date.label();
                if is_today {
                    label.push_str(", today");
                }
                let events = events.count();
                if events > 0 {
                    label.push_str(&format!(", {}", crate::access::counted(events, "event")));
                }
                response.widget_info(|| {
                    WidgetInfo::selected(WidgetType::SelectableLabel, true, active, &label)
                });
                if response.clicked() {
                    selected_day = date;
                    ui.ctx()
                        .memory_mut(|memory| memory.request_focus(grid_focus));
                }
                if active {
                    ui.painter().circle_filled(center, 13.0, colors().accent);
                } else if is_today {
                    ui.painter()
                        .circle_stroke(center, 13.0, Stroke::new(1.0_f32, colors().accent));
                } else if response.hovered() {
                    ui.painter().rect_filled(cell, 6.0, colors().hover);
                }
                if response.has_focus() {
                    ui.painter().rect_stroke(
                        cell,
                        6.0,
                        Stroke::new(1.0_f32, colors().accent),
                        StrokeKind::Inside,
                    );
                }
                if active {
                    label.push_str("\nArrow keys move by day or week · Page Up/Down changes month · Home returns to today");
                }
                response.on_hover_text(label);
                (day, if active { colors().ink } else { colors().text })
            };
            text(
                ui.painter(),
                center,
                Align2::CENTER_CENTER,
                number.to_string(),
                12.5,
                fonts::REGULAR,
                color,
            );
            let day = first_shown + i64::from(index);
            if let Some(event) = loaded.events.iter().find(|event| event.on(day)) {
                // On the filled circle the dot takes the color of the number.
                let dot = if color == colors().ink {
                    color
                } else {
                    crate::events::list::color(event)
                };
                ui.painter()
                    .circle_filled(center + vec2(0.0, 9.5), 2.0, dot);
            }
        }
        self.calendar_selection = (selected_day != today).then_some(selected_day);
        let extras = Rect::from_min_max(pos2(left, top + EXTRAS), pos2(right, below - 2.0));
        let day = crate::civil::days(
            selected_day.month.year,
            u32::from(selected_day.month.month),
            u32::from(selected_day.day),
        );
        let heading = if selected_day == today {
            "Today".to_owned()
        } else {
            selected_day.label()
        };
        let here = crate::civil::days(now.year, u32::from(now.month), u32::from(now.day))
            * crate::civil::DAY
            + i64::from(now.hour) * 3600
            + i64::from(now.minute) * 60;
        let mut child = ui.new_child(UiBuilder::new().max_rect(extras).id_salt("extras"));
        child.set_clip_rect(extras.intersect(ui.clip_rect()));
        let drawn = egui::ScrollArea::vertical()
            .id_salt("calendar-extras")
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                crate::events::list::show(ui, loaded, &heading, day, here, look.clock_12h);
                #[cfg(target_os = "linux")]
                if crate::timers::serving() {
                    self.timers.show(ui, look.clock_12h);
                }
            });
        let content = drawn.content_size.y;
        let content = if content > 0.0 { content + 6.0 } else { 0.0 };
        if (content - self.extra_content).abs() > 0.5 {
            self.extra_content = content;
            ui.ctx().request_discard("The calendar got its height");
        }
        if !cities.is_empty() {
            ui.painter().hline(
                surface.shrink(1.0).x_range(),
                below,
                Stroke::new(1.0_f32, colors().line),
            );
            #[cfg(target_os = "linux")]
            let times = self.clocks.of(ui.ctx(), &cities, look.clock_12h);
            #[cfg(not(target_os = "linux"))]
            let times: [(String, String); 0] = [];
            for (row, (city, time)) in times.iter().enumerate() {
                let y = below + 6.0 + (row as f32 + 0.5) * CITY;
                let put = |x, align, value: &str, color| {
                    text(
                        ui.painter(),
                        pos2(x, y),
                        align,
                        value,
                        12.5,
                        fonts::REGULAR,
                        color,
                    );
                };
                put(left, Align2::LEFT_CENTER, city, colors().text);
                put(right, Align2::RIGHT_CENTER, time, colors().muted);
            }
        }
        if selected_day != today {
            text(
                ui.painter(),
                pos2(left, footer + 21.0),
                Align2::LEFT_CENTER,
                selected_day.label(),
                12.5,
                fonts::REGULAR,
                colors().muted,
            );
        }
        text(
            ui.painter(),
            jump.center(),
            Align2::CENTER_CENTER,
            "Today",
            12.5,
            fonts::LABEL,
            if selected_day == today {
                colors().muted
            } else {
                colors().accent
            },
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Month {
    pub year: i32,
    pub month: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Date {
    pub(super) month: Month,
    pub(super) day: u16,
}

impl Date {
    pub(super) fn shift_month(self, direction: i32) -> Self {
        let month = self.month.shift(direction);
        Self {
            month,
            day: self.day.min(month.days()),
        }
    }

    pub(super) fn shift_days(self, offset: i32) -> Self {
        debug_assert!((-7..=7).contains(&offset));
        let day = i32::from(self.day) + offset;
        let days = i32::from(self.month.days());
        if day < 1 {
            let month = self.month.shift(-1);
            let day = if month == self.month {
                1
            } else {
                i32::from(month.days()) + day
            };
            Self {
                month,
                day: day as u16,
            }
        } else if day > days {
            let month = self.month.shift(1);
            let day = if month == self.month {
                days
            } else {
                day - days
            };
            Self {
                month,
                day: day as u16,
            }
        } else {
            Self {
                day: day as u16,
                ..self
            }
        }
    }

    pub(super) fn label(self) -> String {
        let weekday = (self.month.first_weekday() + usize::from(self.day - 1)) % 7;
        format!(
            "{}, {} {} {}",
            WEEKDAYS[weekday],
            self.day,
            self.month.name(),
            self.month.year
        )
    }
}

impl Month {
    pub fn name(self) -> &'static str {
        MONTHS[usize::from(self.month - 1)]
    }

    pub(super) fn shift(self, direction: i32) -> Self {
        let index =
            (self.year * 12 + i32::from(self.month) - 1 + direction).clamp(12, 9999 * 12 + 11);
        Self {
            year: index / 12,
            month: (index % 12 + 1) as u16,
        }
    }

    pub fn days(self) -> u16 {
        match self.month {
            4 | 6 | 9 | 11 => 30,
            2 if self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0) => 29,
            2 => 28,
            _ => 31,
        }
    }

    pub fn first_weekday(self) -> usize {
        let years = self.year - 1;
        let before_year = 365 * years + years / 4 - years / 100 + years / 400;
        let before_month: i32 = (1..self.month)
            .map(|month| {
                i32::from(
                    Self {
                        year: self.year,
                        month,
                    }
                    .days(),
                )
            })
            .sum();
        ((before_year + before_month) % 7) as usize
    }
}
