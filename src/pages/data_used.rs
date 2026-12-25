//! How much each network has carried, on the Network page.
#[path = "../linux/pages/data_used.rs"]
mod native;

use crate::{
    center::{self, Job},
    data_used::count::Counted,
    desktop::switch_row,
};
use eframe::egui::{Rect, Sense, Ui, pos2, vec2};
use std::time::{Duration, Instant};
use wiz_ui::{palette, settings::settings_card};

const COUNT: &str = "Count data used";
const SHOWN_DAYS: i64 = 30;
/// The file changes once a minute.
const OLD: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct Card {
    found: Option<(String, Counted)>,
    read: Job<(String, Counted)>,
    at: Option<Instant>,
    forget: Job<Result<(), String>>,
    failed: Option<String>,
}

impl Card {
    pub fn show(&mut self, ui: &mut Ui, on: &mut bool) {
        if let Some(found) = self.read.finished() {
            self.found = Some(found);
        }
        if let Some(result) = self.forget.finished() {
            self.failed = result.err();
            (self.found, self.at) = (None, None);
        }
        if *on && !self.read.busy() && self.at.is_none_or(|at| at.elapsed() > OLD) {
            self.at = Some(Instant::now());
            self.read.start(ui, native::read);
        }
        settings_card(ui, "Data used", None, |ui| {
            let before = *on;
            switch_row(ui, COUNT, on);
            center::muted(
                ui,
                "Counted once a minute and kept on this computer for 60 days. Turning it off deletes it.",
            );
            if before && !*on {
                self.forget.start(ui, native::forget);
            }
            if let Some(error) = &self.failed {
                center::warning(ui, error);
            }
            if !*on {
                return;
            }
            let Some((today, counted)) = &self.found else {
                return center::waiting(ui, "Reading");
            };
            let networks = counted.networks(today);
            if networks.is_empty() {
                center::muted(ui, "Nothing has been counted yet.");
            }
            for (name, now, month) in &networks {
                ui.add_space(8.);
                center::row(ui, name, &detail(*now, *month), |_| {});
                chart(ui, &counted.by_day(name, today, SHOWN_DAYS));
            }
        });
    }
}

fn detail(today: (u64, u64), month: (u64, u64)) -> String {
    let part = |(received, sent): (u64, u64)| {
        format!(
            "{} ({} down, {} up)",
            size(received.saturating_add(sent)),
            size(received),
            size(sent)
        )
    };
    format!("Today {}. This month {}.", part(today), part(month))
}

fn size(bytes: u64) -> String {
    let bytes = bytes as f64;
    if bytes >= 1e9 {
        format!("{:.1} GB", bytes / 1e9)
    } else if bytes >= 1e6 {
        format!("{:.0} MB", bytes / 1e6)
    } else {
        format!("{:.0} kB", bytes / 1e3)
    }
}

/// One bar for each day, the newest on the right. The highest day fills it.
fn chart(ui: &mut Ui, days: &[(String, u64)]) {
    let colors = palette(ui.ctx());
    let most = days.iter().map(|(_, bytes)| *bytes).max().unwrap_or(0);
    let width = ui.available_width();
    let (area, _) = ui.allocate_exact_size(vec2(width, 48.), Sense::hover());
    let step = area.width() / days.len().max(1) as f32;
    for (index, (day, bytes)) in days.iter().enumerate() {
        let left = area.left() + step * index as f32;
        let slot = Rect::from_min_size(pos2(left, area.top()), vec2(step, area.height()));
        let share = *bytes as f32 / most.max(1) as f32;
        let height = (area.height() * share).max(if *bytes > 0 { 2. } else { 1. });
        let bar = Rect::from_min_max(
            pos2(slot.left() + 1., area.bottom() - height),
            pos2(slot.right() - 1., area.bottom()),
        );
        let color = if *bytes > 0 {
            colors.accent
        } else {
            colors.line
        };
        ui.painter().rect_filled(bar, 1, color);
        ui.interact(slot, ui.id().with((day, bytes)), Sense::hover())
            .on_hover_text(format!("{day}: {}", size(*bytes)));
    }
    let note = format!("The last {SHOWN_DAYS} days. Highest day: {}.", size(most));
    center::muted(ui, &note);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_written_like_people_read_them() {
        assert_eq!(size(0), "0 kB");
        assert_eq!(size(12_000_000), "12 MB");
        assert_eq!(size(4_250_000_000), "4.2 GB");
    }
}
