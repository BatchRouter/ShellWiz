use std::mem;
use std::ptr::null;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, Context, Event, Key, Modifiers, MouseWheelUnit, Painter, Pos2, Rect,
    Response, Sense, Shape, Slider, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, WidgetType,
    pos2, vec2,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::NetworkManagement::IpHelper::GetNetworkConnectivityHint;
use windows_sys::Win32::Networking::WinSock::{
    NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintConstrainedInternetAccess,
    NetworkConnectivityLevelHintInternetAccess, NetworkConnectivityLevelHintLocalAccess,
    NetworkConnectivityLevelHintNone,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use wiz_ui::{
    Product, fonts,
    icons::{self, Icon},
};

use crate::Action;

fn colors() -> wiz_ui::Palette {
    wiz_ui::theme::current(Product::ShellWiz)
}
const AMBER: Color32 = Color32::from_rgb(242, 194, 123);
const MONTHS: [&str; 12] = [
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
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const VOLUME_FEEDBACK_SECONDS: f64 = 1.0;
const VOLUME_WHEEL_STEP: i32 = 2;

#[derive(Default)]
pub struct Tray {
    worker: Option<StatusWorker>,
    calendar_selection: Option<Date>,
    live_volume_wheel: bool,
    wheel_fraction: f32,
    volume_feedback_until: f64,
}

impl Tray {
    pub fn set_live_volume_wheel(&mut self, enabled: bool) {
        self.live_volume_wheel = enabled;
        if !enabled {
            self.wheel_fraction = 0.0;
            self.volume_feedback_until = 0.0;
        }
    }

    pub fn indicator_width(&mut self, ctx: &Context) -> f32 {
        if self.worker(ctx).snapshot().battery.is_some() {
            88.0
        } else {
            64.0
        }
    }

    pub fn indicators(&mut self, ui: &mut Ui, rect: Rect) -> String {
        let mut status = self.worker(ui.ctx()).snapshot();
        let center = rect.center();
        let count = if status.battery.is_some() { 3.0 } else { 2.0 };
        let pitch = rect.width() / count;
        let first = center - vec2(pitch * (count - 1.0) * 0.5, 0.0);
        let speaker = first + vec2(pitch, 0.0);
        let speaker_hit =
            Rect::from_center_size(speaker, vec2(pitch.min(20.0), 24.0)).intersect(rect);
        let now = ui.input(|input| input.time);
        if self.live_volume_wheel && status.audio.is_some() && ui.rect_contains_pointer(speaker_hit)
        {
            let steps = self.wheel_steps(ui);
            if steps != 0
                && let Some(audio) = self.worker(ui.ctx()).update_volume(|volume| {
                    i32::from(volume)
                        .saturating_add(steps.saturating_mul(VOLUME_WHEEL_STEP))
                        .clamp(0, 100) as u8
                })
            {
                status.audio = Some(audio);
                self.volume_feedback_until = now + VOLUME_FEEDBACK_SECONDS;
            }
        } else {
            self.wheel_fraction = 0.0;
        }
        network_icon(ui.painter(), first, 18.0, status.network);
        if let Some(audio) = status.audio.filter(|_| now < self.volume_feedback_until) {
            text(
                ui.painter(),
                speaker,
                Align2::CENTER_CENTER,
                format!("{}%", audio.volume),
                10.0,
                fonts::LABEL,
                colors().accent,
            );
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(self.volume_feedback_until - now));
        } else {
            speaker_icon(ui.painter(), speaker, 18.0, status.audio);
        }
        if let Some(battery) = status.battery {
            battery_icon(ui.painter(), first + vec2(2.0 * pitch, 0.0), 18.0, battery);
        }
        let mut hint = status.hover_label();
        if self.live_volume_wheel && status.audio.is_some() {
            hint.push_str("\nScroll over the speaker to adjust volume");
        }
        hint
    }

    fn wheel_steps(&mut self, ui: &Ui) -> i32 {
        let mut movement = 0.0;
        ui.ctx().input_mut(|input| {
            input.events.retain(|event| {
                let Some(lines) = volume_scroll_lines(event) else {
                    return true;
                };
                movement += lines;
                false
            });
        });
        self.wheel_fraction += movement;
        let steps = self.wheel_fraction.trunc() as i32;
        self.wheel_fraction = self.wheel_fraction.fract();
        steps
    }

    pub fn quick(&mut self, ui: &mut Ui) -> Option<Action> {
        let worker = self.worker(ui.ctx());
        let mut status = worker.snapshot();
        let surface = ui.max_rect();
        let left = surface.left() + 18.0;
        let right = surface.right() - 18.0;
        let top = surface.top();
        let footer = surface.bottom() - 47.0;
        draw_surface(ui.painter(), surface, footer);
        text(
            ui.painter(),
            pos2(left, top + 23.0),
            Align2::LEFT_CENTER,
            "Quick settings",
            17.0,
            fonts::LABEL,
            colors().text,
        );
        if let Some(battery) = status.battery {
            let badge = at(right - 66.0, top + 11.0, 66.0, 24.0);
            ui.painter().rect_filled(badge, 7.0, colors().surface);
            battery_icon(
                ui.painter(),
                badge.left_center() + vec2(15.0, 0.0),
                17.0,
                battery,
            );
            text(
                ui.painter(),
                badge.right_center() - vec2(8.0, 0.0),
                Align2::RIGHT_CENTER,
                battery
                    .percent
                    .map_or_else(|| "—".to_owned(), |value| format!("{value}%")),
                12.0,
                fonts::LABEL,
                colors().text,
            );
            ui.interact(badge, ui.make_persistent_id("tray_battery"), Sense::hover())
                .on_hover_text(battery.detail());
        }

        let network = at(left, top + 45.0, right - left, 62.0);
        let audio = at(left, top + 117.0, right - left, 82.0);
        for card in [network, audio] {
            ui.painter().rect_filled(card, 8.0, colors().surface);
            ui.painter().rect_stroke(
                card,
                8.0,
                Stroke::new(1.0_f32, colors().line),
                StrokeKind::Inside,
            );
        }
        let details = button(ui, network, "tray_network", "Network manager");
        icons::paint(
            ui.painter(),
            Rect::from_center_size(network.right_center() - vec2(20., 0.), vec2(16., 16.)),
            Icon::ChevronRight,
            colors().muted,
            colors().muted,
        );
        if details.clicked() {
            return Some(Action::Network);
        }
        let network_center = network.left_center() + vec2(28.0, 0.0);
        ui.painter()
            .circle_filled(network_center, 17.0, colors().bg);
        network_icon(ui.painter(), network_center, 19.0, status.network);
        text(
            ui.painter(),
            pos2(left + 54.0, top + 66.0),
            Align2::LEFT_CENTER,
            "Network",
            13.5,
            fonts::LABEL,
            colors().text,
        );
        text(
            ui.painter(),
            pos2(left + 54.0, top + 87.0),
            Align2::LEFT_CENTER,
            status.network.label(),
            12.0,
            fonts::REGULAR,
            colors().muted,
        );

        let mute = at(left + 9.0, top + 141.0, 36.0, 36.0);
        if let Some(audio) = status.audio {
            let label = if audio.muted { "Unmute" } else { "Mute" };
            if button(ui, mute, "tray_mute", label).clicked() {
                worker.set_mute(!audio.muted);
                status = worker.snapshot();
            }
        }
        speaker_icon(ui.painter(), mute.center(), 20.0, status.audio);

        let mut volume = status.audio.map_or(0, |audio| audio.volume);
        let track = at(left + 54.0, top + 146.0, right - left - 73.0, 28.0);
        let response = ui
            .scope_builder(UiBuilder::new().max_rect(track), |ui| {
                ui.spacing_mut().slider_width = track.width();
                ui.spacing_mut().interact_size.y = track.height();
                ui.visuals_mut().selection.bg_fill = colors().accent;
                ui.add_enabled(
                    status.audio.is_some(),
                    Slider::new(&mut volume, 0..=100)
                        .show_value(false)
                        .trailing_fill(true)
                        .smart_aim(false),
                )
            })
            .inner;
        let volume_label = if status.audio.is_some() {
            format!("{volume}%")
        } else {
            "Unavailable".to_owned()
        };
        let label = ui
            .scope_builder(
                UiBuilder::new()
                    .max_rect(at(left + 54.0, top + 125.0, 100.0, 18.0))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
                |ui| {
                    ui.label(
                        fonts::weight(ui.ctx(), "Volume", fonts::LABEL)
                            .size(13.5)
                            .color(colors().text),
                    )
                },
            )
            .inner;
        if response.labelled_by(label.id).changed() {
            let _ = worker.update_volume(|_| volume);
        }
        text(
            ui.painter(),
            pos2(right - 14.0, top + 134.0),
            Align2::RIGHT_CENTER,
            volume_label,
            12.0,
            fonts::REGULAR,
            colors().muted,
        );

        let mixer = at(left, footer + 8.0, 120.0, 31.0);
        let audio = button(ui, mixer, "tray_mixer", "Audio mixer");
        icons::paint(
            ui.painter(),
            Rect::from_center_size(mixer.left_center() + vec2(18., 0.), vec2(16., 16.)),
            Icon::Audio,
            colors().accent,
            colors().accent,
        );
        text(
            ui.painter(),
            mixer.left_center() + vec2(34., 0.),
            Align2::LEFT_CENTER,
            "Audio mixer",
            12.5,
            fonts::LABEL,
            colors().text,
        );
        if audio.clicked() {
            return Some(Action::Mixer);
        }
        let settings = at(right - 104.0, footer + 8.0, 104.0, 31.0);
        let response = button(ui, settings, "tray_settings", "Settings");
        let center = settings.left_center() + vec2(18.0, 0.0);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(center, vec2(16.0, 16.0)),
            Icon::Settings,
            colors().accent,
            colors().accent,
        );
        text(
            ui.painter(),
            settings.left_center() + vec2(34.0, 0.0),
            Align2::LEFT_CENTER,
            "Settings",
            12.5,
            fonts::LABEL,
            colors().text,
        );
        response.clicked().then_some(Action::Settings)
    }

    pub fn calendar(&mut self, ui: &mut Ui) {
        let mut now = SYSTEMTIME::default();
        unsafe { GetLocalTime(&mut now) };
        let today = Date {
            month: Month {
                year: i32::from(now.wYear),
                month: now.wMonth.clamp(1, 12),
            },
            day: now.wDay,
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
        ui.ctx().input_mut(|input| {
            if input.consume_key(Modifiers::NONE, Key::Home) {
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
        draw_surface(ui.painter(), surface, footer);

        let time = format!("{:02}:{:02}", now.wHour, now.wMinute);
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
            ][usize::from(now.wDayOfWeek)],
            now.wDay,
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

        let cell_width = (right - left) / 7.0;
        for (index, label) in WEEKDAYS.iter().enumerate() {
            let x = left + (index as f32 + 0.5) * cell_width;
            text(
                ui.painter(),
                pos2(x, top + 144.0),
                Align2::CENTER_CENTER,
                *label,
                11.5,
                fonts::LABEL,
                colors().muted,
            );
        }
        let leading = month.first_weekday() as i32;
        let days = i32::from(month.days());
        let previous_days = i32::from(month.shift(-1).days());
        let mut selected_day = selected;
        for index in 0..42 {
            let x = left + ((index % 7) as f32 + 0.5) * cell_width;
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
                let mut label = date.label();
                if is_today {
                    label.push_str(" · Today");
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
        }
        self.calendar_selection = (selected_day != today).then_some(selected_day);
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

    fn worker(&mut self, ctx: &Context) -> &StatusWorker {
        self.worker
            .get_or_insert_with(|| StatusWorker::start(ctx.clone()))
    }
}

fn at(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(width, height))
}

fn volume_scroll_lines(event: &Event) -> Option<f32> {
    let Event::MouseWheel {
        unit,
        delta,
        modifiers,
        ..
    } = event
    else {
        return None;
    };
    if *modifiers != Modifiers::NONE || !delta.y.is_finite() || delta.y.abs() <= delta.x.abs() {
        return None;
    }
    let lines = match unit {
        MouseWheelUnit::Line => delta.y,
        MouseWheelUnit::Point => delta.y / 40.0,
        MouseWheelUnit::Page => return None,
    };
    Some(lines.clamp(-50.0, 50.0))
}

pub(crate) fn draw_surface(painter: &Painter, surface: Rect, footer: f32) {
    painter.rect_filled(surface, 12.0, colors().panel);
    painter.rect_filled(
        Rect::from_min_max(pos2(surface.left(), footer), surface.right_bottom()),
        eframe::egui::CornerRadius {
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
        footer,
        Stroke::new(1.0_f32, colors().line),
    );
}

fn text(
    painter: &Painter,
    point: Pos2,
    align: Align2,
    label: impl ToString,
    size: f32,
    weight: f32,
    color: Color32,
) {
    painter.text(
        point,
        align,
        label,
        fonts::font(painter.ctx(), size, weight),
        color,
    );
}

pub(crate) fn button(ui: &Ui, rect: Rect, id: &str, label: &str) -> Response {
    let response = ui.interact(rect, ui.make_persistent_id(id), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label));
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(rect, 7.0, colors().surface);
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            rect,
            7.0,
            Stroke::new(1.0_f32, colors().accent),
            StrokeKind::Inside,
        );
    }
    response.on_hover_text(label)
}

fn chevron(painter: &Painter, center: Pos2, direction: f32) {
    painter.add(Shape::line(
        vec![
            center + vec2(-direction * 2.0, -4.0),
            center + vec2(direction * 2.0, 0.0),
            center + vec2(-direction * 2.0, 4.0),
        ],
        Stroke::new(1.6_f32, colors().text),
    ));
}

fn network_icon(painter: &Painter, center: Pos2, size: f32, state: Network) {
    let scale = size / 20.0;
    let point = |x, y| center + vec2(x, y) * scale;
    let color = match state {
        Network::Online => colors().accent,
        Network::Local | Network::Limited => colors().accent,
        Network::Offline | Network::Unknown => colors().muted,
    };
    let stroke = Stroke::new(1.45 * scale, color);
    painter.circle_stroke(center, 7.8 * scale, stroke);
    if state == Network::Unknown {
        unknown_mark(painter, center, scale * 0.95, color);
        return;
    }
    let inner = Stroke::new(1.1 * scale, color);
    painter.line_segment([point(-7.5, 0.0), point(7.5, 0.0)], inner);
    for direction in [-1.0, 1.0] {
        painter.add(Shape::line(
            vec![
                point(0.0, -7.7),
                point(direction * 2.3, -5.7),
                point(direction * 3.2, -3.1),
                point(direction * 3.5, 0.0),
                point(direction * 3.2, 3.1),
                point(direction * 2.3, 5.7),
                point(0.0, 7.7),
            ],
            inner,
        ));
    }
    if state == Network::Offline {
        painter.line_segment(
            [point(-8.4, 8.4), point(8.4, -8.4)],
            Stroke::new(1.8 * scale, colors().muted),
        );
    } else if matches!(state, Network::Local | Network::Limited) {
        painter.circle_filled(point(6.5, 6.1), 2.0 * scale, AMBER);
    }
}

fn speaker_icon(painter: &Painter, center: Pos2, size: f32, audio: Option<Audio>) {
    let scale = size / 20.0;
    let point = |x, y| center + vec2(x, y) * scale;
    let color = match audio {
        Some(audio) if !audio.muted => colors().accent,
        Some(_) | None => colors().muted,
    };
    let stroke = Stroke::new(1.45 * scale, color);
    painter.add(Shape::closed_line(
        vec![
            point(-8.4, -2.7),
            point(-5.3, -2.7),
            point(-1.3, -6.4),
            point(-1.3, 6.4),
            point(-5.3, 2.7),
            point(-8.4, 2.7),
        ],
        stroke,
    ));
    if let Some(audio) = audio {
        if audio.muted {
            let mute = Stroke::new(1.5 * scale, colors().muted);
            painter.line_segment([point(2.4, -2.5), point(7.4, 2.5)], mute);
            painter.line_segment([point(7.4, -2.5), point(2.4, 2.5)], mute);
        } else if audio.volume > 0 {
            painter.add(Shape::line(
                vec![
                    point(2.1, -3.2),
                    point(3.4, -1.6),
                    point(3.9, 0.0),
                    point(3.4, 1.6),
                    point(2.1, 3.2),
                ],
                stroke,
            ));
            if audio.volume >= 45 {
                painter.add(Shape::line(
                    vec![
                        point(5.1, -6.1),
                        point(7.2, -3.5),
                        point(8.0, 0.0),
                        point(7.2, 3.5),
                        point(5.1, 6.1),
                    ],
                    stroke,
                ));
            }
        }
    } else {
        unknown_mark(painter, point(5.0, 0.0), scale * 0.82, colors().muted);
    }
}

fn unknown_mark(painter: &Painter, center: Pos2, scale: f32, color: Color32) {
    let point = |x, y| center + vec2(x, y) * scale;
    painter.add(Shape::line(
        vec![
            point(-1.6, -2.2),
            point(-0.8, -3.2),
            point(1.0, -3.2),
            point(1.6, -2.2),
            point(1.3, -1.0),
            point(0.0, 0.1),
            point(0.0, 1.1),
        ],
        Stroke::new(1.15 * scale, color),
    ));
    painter.circle_filled(point(0.0, 3.0), 0.65 * scale, color);
}

fn battery_icon(painter: &Painter, center: Pos2, size: f32, battery: Battery) {
    let scale = size / 20.0;
    let point = |x, y| center + vec2(x, y) * scale;
    let color = match battery.power {
        BatteryPower::Charging => colors().accent,
        BatteryPower::OnBattery if battery.percent.is_some_and(|percent| percent <= 20) => AMBER,
        _ => colors().accent,
    };
    painter.rect_stroke(
        Rect::from_min_max(point(-9.0, -4.7), point(7.0, 4.7)),
        2.3 * scale,
        Stroke::new(1.35 * scale, color),
        StrokeKind::Inside,
    );
    painter.line_segment(
        [point(8.7, -1.4), point(8.7, 1.4)],
        Stroke::new(1.4 * scale, color),
    );
    if battery.power == BatteryPower::Charging {
        painter.add(Shape::line(
            vec![
                point(0.0, -3.0),
                point(-2.2, 0.2),
                point(0.3, 0.2),
                point(-0.8, 3.0),
            ],
            Stroke::new(1.45 * scale, colors().accent),
        ));
    } else if let Some(percent) = battery.percent {
        let fill = f32::from(percent) * 0.125;
        if fill > 0.0 {
            painter.rect_filled(
                Rect::from_min_max(point(-7.3, -2.9), point(-7.3 + fill, 2.9)),
                1.15 * scale,
                color,
            );
        }
    } else {
        painter.line_segment(
            [point(-2.4, 0.0), point(0.4, 0.0)],
            Stroke::new(1.2 * scale, color),
        );
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Month {
    year: i32,
    month: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Date {
    month: Month,
    day: u16,
}

impl Date {
    fn shift_month(self, direction: i32) -> Self {
        let month = self.month.shift(direction);
        Self {
            month,
            day: self.day.min(month.days()),
        }
    }

    fn shift_days(self, offset: i32) -> Self {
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

    fn label(self) -> String {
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
    fn name(self) -> &'static str {
        MONTHS[usize::from(self.month - 1)]
    }

    fn shift(self, direction: i32) -> Self {
        let index =
            (self.year * 12 + i32::from(self.month) - 1 + direction).clamp(12, 9999 * 12 + 11);
        Self {
            year: index / 12,
            month: (index % 12 + 1) as u16,
        }
    }

    fn days(self) -> u16 {
        match self.month {
            4 | 6 | 9 | 11 => 30,
            2 if self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0) => 29,
            2 => 28,
            _ => 31,
        }
    }

    fn first_weekday(self) -> usize {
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

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Network {
    Online,
    Local,
    Limited,
    Offline,
    #[default]
    Unknown,
}

impl Network {
    fn label(self) -> &'static str {
        match self {
            Self::Online => "Internet connected",
            Self::Local => "Local network only",
            Self::Limited => "Limited internet access",
            Self::Offline => "Offline",
            Self::Unknown => "Status unavailable",
        }
    }

    fn read() -> Self {
        let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
        if unsafe { GetNetworkConnectivityHint(&mut hint) } != 0 {
            return Self::Unknown;
        }
        let level = hint.ConnectivityLevel;
        if level == NetworkConnectivityLevelHintInternetAccess {
            Self::Online
        } else if level == NetworkConnectivityLevelHintLocalAccess {
            Self::Local
        } else if level == NetworkConnectivityLevelHintConstrainedInternetAccess {
            Self::Limited
        } else if level == NetworkConnectivityLevelHintNone {
            Self::Offline
        } else {
            Self::Unknown
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Audio {
    volume: u8,
    muted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BatteryPower {
    Charging,
    PluggedIn,
    OnBattery,
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Battery {
    percent: Option<u8>,
    power: BatteryPower,
}

impl Battery {
    fn read() -> Option<Self> {
        let mut status = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
            return None;
        }
        Self::from_status(status)
    }

    fn from_status(status: SYSTEM_POWER_STATUS) -> Option<Self> {
        const NO_BATTERY: u8 = 0x80;
        const CHARGING: u8 = 0x08;
        // The unknown battery flag (255) also has NO_BATTERY set.
        if status.BatteryFlag & NO_BATTERY != 0 {
            return None;
        }
        let power = if status.BatteryFlag & CHARGING != 0 {
            BatteryPower::Charging
        } else {
            match status.ACLineStatus {
                0 => BatteryPower::OnBattery,
                1 => BatteryPower::PluggedIn,
                _ => BatteryPower::Unknown,
            }
        };
        Some(Self {
            percent: (status.BatteryLifePercent <= 100).then_some(status.BatteryLifePercent),
            power,
        })
    }

    fn detail(self) -> String {
        let level = self.percent.map_or_else(
            || "Level unavailable".to_owned(),
            |value| format!("{value}%"),
        );
        let power = match self.power {
            BatteryPower::Charging => "Charging",
            BatteryPower::PluggedIn => "Plugged in",
            BatteryPower::OnBattery => "On battery",
            BatteryPower::Unknown => "Power source unavailable",
        };
        format!("{level} · {power}")
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Status {
    network: Network,
    audio: Option<Audio>,
    battery: Option<Battery>,
}

impl Status {
    fn hover_label(self) -> String {
        let network = self.network.label();
        let audio = match self.audio {
            Some(Audio {
                volume,
                muted: true,
            }) => format!("Muted ({volume}%)"),
            Some(Audio {
                volume,
                muted: false,
            }) => format!("{volume}%"),
            None => "Unavailable".to_owned(),
        };
        if let Some(battery) = self.battery {
            format!(
                "Network: {network}\nVolume: {audio}\nBattery: {}",
                battery.detail()
            )
        } else {
            format!("Network: {network}\nVolume: {audio}")
        }
    }
}

#[derive(Default)]
struct AudioChanges {
    volume: Option<u8>,
    mute: Option<bool>,
}

#[derive(Default)]
struct SharedStatus {
    status: Status,
    pending: AudioChanges,
}

impl SharedStatus {
    fn update_volume(&mut self, change: impl FnOnce(u8) -> u8) -> Option<(Audio, bool)> {
        let audio = self.status.audio.as_mut()?;
        let volume = change(audio.volume);
        let changed = volume != audio.volume;
        if changed {
            audio.volume = volume;
            self.pending.volume = Some(volume);
        }
        Some((*audio, changed))
    }

    fn publish(&mut self, mut status: Status) -> bool {
        if self.pending.volume.is_some() || self.pending.mute.is_some() {
            status.audio = status.audio.or(self.status.audio);
            if let Some(audio) = &mut status.audio {
                audio.volume = self.pending.volume.unwrap_or(audio.volume);
                audio.muted = self.pending.mute.unwrap_or(audio.muted);
            }
        }
        mem::replace(&mut self.status, status) != status
    }
}

struct StatusWorker {
    shared: Arc<Mutex<SharedStatus>>,
    wake: SyncSender<()>,
}

impl StatusWorker {
    fn start(ctx: Context) -> Self {
        let shared = Arc::new(Mutex::new(SharedStatus::default()));
        let thread_state = shared.clone();
        let (wake, requests) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let devices: Option<IMMDeviceEnumerator> = if com {
                unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()
            } else {
                None
            };
            loop {
                let pending = mem::take(&mut thread_state.lock().unwrap().pending);
                let audio = devices
                    .as_ref()
                    .and_then(|devices| read_audio(devices, pending));
                let status = Status {
                    network: Network::read(),
                    audio,
                    battery: Battery::read(),
                };
                let changed = thread_state.lock().unwrap().publish(status);
                if changed {
                    ctx.request_repaint();
                }
                if requests.recv_timeout(Duration::from_millis(850))
                    == Err(RecvTimeoutError::Disconnected)
                {
                    break;
                }
            }
            drop(devices);
            if com {
                unsafe { CoUninitialize() };
            }
        });
        Self { shared, wake }
    }

    fn snapshot(&self) -> Status {
        self.shared.lock().unwrap().status
    }

    fn update_volume(&self, change: impl FnOnce(u8) -> u8) -> Option<Audio> {
        let (audio, changed) = self.shared.lock().unwrap().update_volume(change)?;
        if changed {
            let _ = self.wake.try_send(());
        }
        Some(audio)
    }

    fn set_mute(&self, mute: bool) {
        let mut shared = self.shared.lock().unwrap();
        if let Some(audio) = &mut shared.status.audio {
            audio.muted = mute;
            shared.pending.mute = Some(mute);
            let _ = self.wake.try_send(());
        }
    }
}

fn read_audio(devices: &IMMDeviceEnumerator, pending: AudioChanges) -> Option<Audio> {
    let device = unsafe { devices.GetDefaultAudioEndpoint(eRender, eMultimedia) }.ok()?;
    let endpoint: IAudioEndpointVolume = unsafe { device.Activate(CLSCTX_ALL, None) }.ok()?;
    if let Some(volume) = pending.volume {
        let _ = unsafe { endpoint.SetMasterVolumeLevelScalar(f32::from(volume) / 100.0, null()) };
    }
    if let Some(mute) = pending.mute {
        let _ = unsafe { endpoint.SetMute(mute, null()) };
    }
    let volume = unsafe { endpoint.GetMasterVolumeLevelScalar() }.ok()?;
    let muted = unsafe { endpoint.GetMute() }.ok()?.as_bool();
    Some(Audio {
        volume: (volume.clamp(0.0, 1.0) * 100.0).round() as u8,
        muted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_is_hidden_when_windows_reports_absent_or_unknown() {
        for flags in [128, 255] {
            let status = SYSTEM_POWER_STATUS {
                BatteryFlag: flags,
                BatteryLifePercent: 255,
                ..Default::default()
            };
            assert!(Battery::from_status(status).is_none());
        }
    }

    #[test]
    fn battery_distinguishes_charging_plugged_in_and_unknown_level() {
        let mut status = SYSTEM_POWER_STATUS {
            ACLineStatus: 1,
            BatteryFlag: 8,
            BatteryLifePercent: 78,
            ..Default::default()
        };
        assert_eq!(
            Battery::from_status(status).unwrap().detail(),
            "78% · Charging"
        );
        status.BatteryFlag = 1;
        assert_eq!(
            Battery::from_status(status).unwrap().detail(),
            "78% · Plugged in"
        );
        status.ACLineStatus = 0;
        status.BatteryLifePercent = 255;
        assert_eq!(
            Battery::from_status(status).unwrap().detail(),
            "Level unavailable · On battery",
        );
    }

    #[test]
    fn hover_labels_reflect_live_states_and_only_include_present_battery() {
        let mut status = Status {
            network: Network::Offline,
            audio: Some(Audio {
                volume: 37,
                muted: true,
            }),
            battery: None,
        };
        assert_eq!(
            status.hover_label(),
            "Network: Offline\nVolume: Muted (37%)"
        );
        status.network = Network::Unknown;
        status.audio = None;
        status.battery = Some(Battery {
            percent: Some(19),
            power: BatteryPower::OnBattery,
        });
        assert_eq!(
            status.hover_label(),
            "Network: Status unavailable\nVolume: Unavailable\nBattery: 19% · On battery",
        );
    }

    #[test]
    fn month_navigates_across_year_end() {
        let january = Month {
            year: 2027,
            month: 1,
        };
        let december = january.shift(-1);
        assert_eq!((december.year, december.month), (2026, 12));
        assert!(december.shift(1) == january);
    }

    #[test]
    fn calendar_matches_gregorian_dates() {
        assert_eq!(
            Month {
                year: 2026,
                month: 12
            }
            .first_weekday(),
            1
        );
        assert_eq!(
            Month {
                year: 2024,
                month: 2
            }
            .first_weekday(),
            3
        );
        assert_eq!(
            Month {
                year: 2024,
                month: 2
            }
            .days(),
            29
        );
        assert_eq!(
            Month {
                year: 2100,
                month: 2
            }
            .days(),
            28
        );
    }

    #[test]
    fn selected_date_movement_crosses_months_and_clamps_to_valid_days() {
        let date = |year, month, day| Date {
            month: Month { year, month },
            day,
        };
        assert_eq!(date(2024, 3, 1).shift_days(-1), date(2024, 2, 29));
        assert_eq!(date(2026, 12, 31).shift_days(7), date(2027, 1, 7));
        assert_eq!(date(2026, 1, 31).shift_month(1), date(2026, 2, 28));
        assert_eq!(date(1, 1, 2).shift_days(-7), date(1, 1, 1));
        assert_eq!(date(9999, 12, 30).shift_days(7), date(9999, 12, 31));
        assert_eq!(date(2026, 12, 15).label(), "Tue, 15 December 2026");
    }

    #[test]
    fn only_plain_vertical_wheel_input_moves_volume() {
        let event = |unit, x, y, modifiers| Event::MouseWheel {
            unit,
            delta: vec2(x, y),
            phase: egui::TouchPhase::Move,
            modifiers,
        };
        assert_eq!(
            volume_scroll_lines(&event(MouseWheelUnit::Line, 0.0, 1.0, Modifiers::NONE)),
            Some(1.0)
        );
        assert_eq!(
            volume_scroll_lines(&event(MouseWheelUnit::Point, 0.0, -20.0, Modifiers::NONE)),
            Some(-0.5)
        );
        assert_eq!(
            volume_scroll_lines(&event(MouseWheelUnit::Line, 2.0, 1.0, Modifiers::NONE)),
            None
        );
        assert_eq!(
            volume_scroll_lines(&event(MouseWheelUnit::Line, 0.0, 1.0, Modifiers::CTRL)),
            None
        );
        assert_eq!(
            volume_scroll_lines(&event(MouseWheelUnit::Page, 0.0, 1.0, Modifiers::NONE)),
            None
        );
    }

    #[test]
    fn rapid_volume_requests_keep_the_latest_value_during_worker_refresh() {
        let status = |volume| Status {
            audio: Some(Audio {
                volume,
                muted: true,
            }),
            ..Default::default()
        };
        let mut state = SharedStatus {
            status: status(30),
            ..Default::default()
        };
        assert_eq!(
            state.update_volume(|volume| volume + 2).unwrap().0.volume,
            32
        );
        let previous_write = mem::take(&mut state.pending);
        assert_eq!(
            state.update_volume(|volume| volume + 2).unwrap().0.volume,
            34
        );
        state.publish(status(previous_write.volume.unwrap()));
        assert_eq!(state.status.audio.unwrap().volume, 34);
        assert!(state.status.audio.unwrap().muted);
        state.publish(Status::default());
        assert_eq!(state.status.audio.unwrap().volume, 34);
        assert_eq!(state.pending.volume, Some(34));
        mem::take(&mut state.pending);
        state.publish(status(34));
        assert_eq!(state.status.audio.unwrap().volume, 34);
    }
}
