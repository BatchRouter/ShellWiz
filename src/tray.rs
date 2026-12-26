use std::mem;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, Context, Event, Key, Modifiers, MouseWheelUnit, Painter, Pos2, Rect,
    Response, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, WidgetType, pos2, vec2,
};
use wiz_ui::{
    Product, fonts,
    icons::{self, Icon},
};

use crate::{
    Action,
    model::BatteryText,
    panels::{battery::Battery as Batteries, players::Players, tiles::Tiles},
};

#[cfg_attr(target_os = "linux", path = "linux/tray_status.rs")]
mod native;

fn colors() -> wiz_ui::Palette {
    wiz_ui::theme::current(Product::ShellWiz)
}
const AMBER: Color32 = Color32::from_rgb(242, 194, 123);
pub const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const VOLUME_FEEDBACK_SECONDS: f64 = 1.0;
const VOLUME_WHEEL_STEP: i32 = 2;
/// The room of one sign where there are three.
pub(crate) const SIGN: f32 = 88.0 / 3.0;
const TEXT_SIZE: f32 = 11.5;

mod calendar;
#[cfg(target_os = "linux")]
pub use calendar::CITIES;
use calendar::Date;
pub mod week;
#[cfg(any(test, target_os = "linux"))]
pub use calendar::Month;
mod glyphs;
use glyphs::{battery_icon, chevron, speaker_icon};
mod network_glyph;
use network_glyph::network_icon;
mod quick;
#[cfg(target_os = "linux")]
pub mod signs;
mod status;
use status::{Audio, AudioChanges, Battery, BatteryPower, StatusWorker};
pub(crate) use status::{Link, Network, Reach};

#[derive(Default)]
pub struct Tray {
    worker: Option<StatusWorker>,
    calendar_selection: Option<Date>,
    #[cfg(target_os = "linux")]
    clocks: crate::widgets::cities::Clocks,
    live_volume_wheel: bool,
    wheel_fraction: f32,
    volume_feedback_until: f64,
    tiles: Tiles,
    players: Players,
    batteries: Batteries,
    battery_text: BatteryText,
    /// How high the quick panel was drawn last.
    quick_content: f32,
    events: crate::events::list::Days,
    #[cfg(target_os = "linux")]
    timers: crate::timers::panel::Panel,
    /// How high the events and timers below the month were drawn last.
    extra_content: f32,
}

impl Tray {
    pub fn set_live_volume_wheel(&mut self, enabled: bool) {
        self.live_volume_wheel = enabled;
        if !enabled {
            self.wheel_fraction = 0.0;
            self.volume_feedback_until = 0.0;
        }
    }

    pub fn toggle_mute(&mut self, ctx: &Context) {
        let worker = self.worker(ctx);
        if let Some(audio) = worker.snapshot().audio {
            worker.set_mute(!audio.muted);
        }
    }
    pub fn indicator_width(&mut self, ctx: &Context, battery_text: BatteryText) -> f32 {
        self.battery_text = battery_text;
        let Some(battery) = self.worker(ctx).snapshot().battery else {
            return 64.0;
        };
        let words = battery.text(battery_text).map_or(0.0, |words| {
            let font = fonts::font(ctx, TEXT_SIZE, fonts::LABEL);
            let color = colors().text;
            let galley = ctx.fonts_mut(|fonts| fonts.layout_no_wrap(words, font, color));
            galley.size().x.ceil() + 4.0
        });
        88.0 + words
    }

    pub fn indicators(&mut self, ui: &mut Ui, rect: Rect) -> String {
        self.tiles.start(ui.ctx());
        self.batteries.start(ui.ctx());
        let mut status = self.worker(ui.ctx()).snapshot();
        let center = rect.center();
        let count = if status.battery.is_some() { 3.0 } else { 2.0 };
        // Text beside the battery widens only the room of the battery.
        // In a column they stand on top of each other.
        let tall = rect.height() > rect.width();
        let length = if tall { rect.height() } else { rect.width() };
        let pitch = if count > 2.0 { SIGN } else { length / 2.0 };
        let (first, step, reach) = if tall {
            let first = pos2(center.x, rect.top() + pitch * 0.5);
            (first, vec2(0.0, pitch), vec2(24.0, pitch.min(20.0)))
        } else {
            let first = pos2(rect.left() + pitch * 0.5, center.y);
            (first, vec2(pitch, 0.0), vec2(pitch.min(20.0), 24.0))
        };
        let speaker = first + step;
        let speaker_hit = Rect::from_center_size(speaker, reach).intersect(rect);
        let now = ui.input(|input| input.time);
        if self.live_volume_wheel && status.audio.is_some() && ui.rect_contains_pointer(speaker_hit)
        {
            let steps = self.wheel_steps(ui);
            if steps != 0
                && let Some(audio) = self.worker(ui.ctx()).update_volume(|volume| {
                    i32::from(volume)
                        .saturating_add(steps.saturating_mul(VOLUME_WHEEL_STEP))
                        .clamp(0, crate::mixer::loudest(volume).into()) as u8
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
            let place = first + step * 2.0;
            battery_icon(ui.painter(), place, 18.0, battery);
            if let Some(words) = battery.text(self.battery_text) {
                text(
                    ui.painter(),
                    place + vec2(13.0, 0.0),
                    Align2::LEFT_CENTER,
                    words,
                    TEXT_SIZE,
                    fonts::LABEL,
                    colors().text,
                );
            }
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

    fn worker(&mut self, ctx: &Context) -> &StatusWorker {
        self.worker
            .get_or_insert_with(|| StatusWorker::start(ctx.clone()))
    }
}

/// The picture of the speaker, for other windows.
#[cfg(target_os = "linux")]
pub fn speaker(painter: &Painter, center: Pos2, size: f32, volume: u8, muted: bool) {
    speaker_icon(painter, center, size, Some(Audio { volume, muted }));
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

#[cfg(test)]
mod tests;
