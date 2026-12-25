//! Desktop widgets for the system's load and the month.
#[path = "linux/widgets.rs"]
mod native;

use crate::tray::Month;
use eframe::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2,
};
use native::Counters;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use wiz_ui::{
    Product,
    fonts::{HEADING, LABEL, REGULAR, font},
};

const SAMPLE: Duration = Duration::from_secs(2);
const SAMPLES: usize = 45;
const GIB: f64 = (1_u64 << 30) as f64;
pub const WIDTH: f32 = 244.;
pub const SYSTEM_HEIGHT: f32 = 152.;
pub const CALENDAR_HEIGHT: f32 = 214.;

fn colors() -> wiz_ui::Palette {
    wiz_ui::theme::current(Product::ShellWiz)
}

pub fn card(painter: &Painter, rect: Rect, lit: bool) {
    painter.rect(
        rect,
        16,
        colors().bg.gamma_multiply(0.9),
        Stroke::new(
            1.0_f32,
            Color32::from_white_alpha(if lit { 80 } else { 29 }),
        ),
        StrokeKind::Inside,
    );
}

/// Text that stays readable on any picture. Returns the space it uses.
pub fn on_picture(painter: &Painter, at: Pos2, align: Align2, text: &str, font: FontId) -> Rect {
    let dark = Color32::from_black_alpha(80);
    for offset in [vec2(0., 1.), vec2(1., 2.), vec2(-1., 2.), vec2(0., 3.)] {
        painter.text(at + offset, align, text, font.clone(), dark);
    }
    painter.text(at, align, text, font, Color32::WHITE)
}

#[derive(Default)]
pub struct System {
    last: Option<(Instant, Counters)>,
    load: VecDeque<f32>,
    /// Bytes per second in and out.
    traffic: (f64, f64),
    memory: (u64, u64),
}

impl System {
    fn sample(&mut self) {
        let now = Instant::now();
        if self
            .last
            .is_some_and(|(last, _)| now.duration_since(last) < SAMPLE)
        {
            return;
        }
        let counters = native::counters();
        self.memory = native::memory();
        if let Some((then, before)) = self.last.replace((now, counters)) {
            let seconds = now.duration_since(then).as_secs_f64();
            // After sleep, one long step would flatten everything.
            if seconds > 30. {
                self.load.clear();
                return;
            }
            let total = counters.total.saturating_sub(before.total).max(1);
            let busy = counters.busy.saturating_sub(before.busy);
            self.load.push_back((busy as f32 / total as f32).min(1.));
            if self.load.len() > SAMPLES {
                self.load.pop_front();
            }
            let rate = |now: u64, before: u64| now.saturating_sub(before) as f64 / seconds;
            self.traffic = (
                rate(counters.received, before.received),
                rate(counters.sent, before.sent),
            );
        }
    }

    pub fn show(&mut self, painter: &Painter, rect: Rect, lit: bool) {
        self.sample();
        card(painter, rect, lit);
        let ctx = painter.ctx();
        let left = rect.left() + 17.;
        let right = rect.right() - 17.;
        let line = |y: f32, name: &str, value: String| {
            painter.text(
                pos2(left, rect.top() + y),
                Align2::LEFT_CENTER,
                name,
                font(ctx, 13., HEADING),
                colors().text,
            );
            painter.text(
                pos2(right, rect.top() + y),
                Align2::RIGHT_CENTER,
                value,
                font(ctx, 12., REGULAR),
                colors().muted,
            );
        };
        let load = self.load.back().copied().unwrap_or(0.);
        line(22., "Processor", format!("{:.0} %", load * 100.));
        self.graph(
            painter,
            Rect::from_min_max(pos2(left, rect.top() + 36.), pos2(right, rect.top() + 72.)),
        );
        let (used, total) = self.memory;
        line(
            92.,
            "Memory",
            format!("{:.1} of {:.0} GB", used as f64 / GIB, total as f64 / GIB),
        );
        let track = Rect::from_min_max(
            pos2(left, rect.top() + 104.),
            pos2(right, rect.top() + 108.),
        );
        painter.rect_filled(track, 2, colors().surface);
        let mut fill = track;
        fill.max.x = left + track.width() * (used as f32 / total.max(1) as f32).min(1.);
        painter.rect_filled(fill, 2, colors().accent);
        line(
            130.,
            "Network",
            format!("{} in, {} out", rate(self.traffic.0), rate(self.traffic.1)),
        );
    }

    fn graph(&self, painter: &Painter, area: Rect) {
        painter.rect_filled(area, 4, colors().surface.gamma_multiply(0.6));
        let step = area.width() / (SAMPLES - 1) as f32;
        let start = area.right() - step * self.load.len().saturating_sub(1) as f32;
        let points: Vec<_> = self
            .load
            .iter()
            .enumerate()
            .map(|(index, load)| {
                let height = (area.height() - 4.) * load;
                pos2(start + step * index as f32, area.bottom() - 2. - height)
            })
            .collect();
        if points.len() > 1 {
            let accent = colors().accent;
            for pair in points.windows(2) {
                let ground = |point: Pos2| pos2(point.x, area.bottom());
                painter.add(Shape::convex_polygon(
                    vec![pair[0], pair[1], ground(pair[1]), ground(pair[0])],
                    accent.gamma_multiply(0.2),
                    Stroke::NONE,
                ));
            }
            painter.add(Shape::line(points, Stroke::new(1.5_f32, accent)));
        }
    }
}

fn rate(bytes: f64) -> String {
    if bytes >= 1e6 {
        format!("{:.1} MB/s", bytes / 1e6)
    } else {
        format!("{:.0} kB/s", bytes / 1e3)
    }
}

pub fn calendar(painter: &Painter, rect: Rect) {
    let now = shellwiz::native::local_time();
    let month = Month {
        year: now.year,
        month: now.month.clamp(1, 12),
    };
    card(painter, rect, false);
    let ctx = painter.ctx();
    painter.text(
        rect.min + vec2(17., 22.),
        Align2::LEFT_CENTER,
        format!("{} {}", month.name(), month.year),
        font(ctx, 14., HEADING),
        colors().text,
    );
    let width = (rect.width() - 24.) / 7.;
    let center = |column: usize, y: f32| {
        pos2(
            rect.left() + 12. + (column as f32 + 0.5) * width,
            rect.top() + y,
        )
    };
    let small = font(ctx, 11.5, LABEL);
    for (column, name) in crate::tray::WEEKDAYS.iter().enumerate() {
        let letters: String = name.chars().take(2).collect();
        painter.text(
            center(column, 46.),
            Align2::CENTER_CENTER,
            letters,
            small.clone(),
            colors().muted,
        );
    }
    for day in 1..=month.days() {
        let index = month.first_weekday() + usize::from(day) - 1;
        let at = center(index % 7, 70. + (index / 7) as f32 * 25.);
        let today = day == now.day;
        if today {
            painter.circle_filled(at, 11.5, colors().accent);
        }
        let ink = if today { colors().ink } else { colors().text };
        painter.text(at, Align2::CENTER_CENTER, day, small.clone(), ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_have_a_fitting_unit() {
        assert_eq!(rate(0.), "0 kB/s");
        assert_eq!(rate(52_300.), "52 kB/s");
        assert_eq!(rate(1_250_000.), "1.2 MB/s");
    }
}
