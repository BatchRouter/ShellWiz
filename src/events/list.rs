//! The days that the calendar of the taskbar shows: which have events, and
//! those of the chosen day below the month.
use super::{Event, Loaded};
use crate::civil::DAY;
use eframe::egui::{self, Align2, Color32, Context, Sense, Ui, pos2, vec2};
use std::sync::mpsc::{self, Receiver};
use wiz_ui::{Product, fonts};

/// Six weeks.
const DAYS: i64 = 42;
const ROW: f32 = 22.0;
const MOST_HIGH: f32 = 132.0;
const TIMES: f32 = 96.0;

/// The events of the shown days, kept while the panel is open.
#[derive(Default)]
pub struct Days {
    first: Option<i64>,
    pass: u64,
    coming: Option<Receiver<Loaded>>,
    loaded: Loaded,
}

impl Days {
    /// What is known about the six weeks that start on `first`. Reads them
    /// beside the screen, also each time the panel is opened again.
    pub fn follow(&mut self, ctx: &Context, first: i64) -> &Loaded {
        let pass = ctx.cumulative_pass_nr();
        let reopened = pass > self.pass + 1;
        self.pass = pass;
        if self.first != Some(first) || reopened {
            if self.first != Some(first) {
                self.loaded = Loaded::default();
            }
            self.first = Some(first);
            let (send, coming) = mpsc::channel();
            self.coming = Some(coming);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                // Tests draw the panel and must not read the person's files.
                if !cfg!(test) {
                    let _ = send.send(super::load(first, DAYS));
                    ctx.request_repaint();
                }
            });
        }
        if let Some(found) = self
            .coming
            .as_ref()
            .and_then(|coming| coming.try_recv().ok())
        {
            self.loaded = found;
            self.coming = None;
            ctx.request_repaint();
        }
        &self.loaded
    }
}

/// The color of the calendar, or the desktop's own.
pub fn color(event: &Event) -> Color32 {
    let accent = wiz_ui::theme::current(Product::ShellWiz).accent;
    let own = event.color;
    own.map_or(accent, |[r, g, b]| Color32::from_rgb(r, g, b))
}

/// The events of a day. Today, those that are over come last.
pub fn of_day(events: &[Event], day: i64, now: i64) -> Vec<(&Event, bool)> {
    let mut found: Vec<_> = events
        .iter()
        .filter(|event| event.on(day))
        .map(|event| (event, !event.all_day && event.end <= now))
        .collect();
    found.sort_by_key(|(_, over)| *over);
    found
}

/// `09:00 – 10:00`, or the part of it that is on this day.
pub fn when(event: &Event, day: i64, twelve: bool) -> String {
    let start = day * DAY;
    if event.all_day || (event.start <= start && event.end >= start + DAY) {
        return "All day".into();
    }
    let time = |at| crate::civil::clock_text(at, twelve);
    match (event.start >= start, event.end <= start + DAY) {
        (true, true) if event.end > event.start => {
            format!("{} – {}", time(event.start), time(event.end))
        }
        (true, _) => time(event.start),
        _ => format!("Until {}", time(event.end)),
    }
}

/// The events of the chosen day, below the month.
pub fn show(ui: &mut Ui, loaded: &Loaded, heading: &str, day: i64, now: i64, twelve: bool) {
    if !loaded.any {
        return;
    }
    let colors = wiz_ui::theme::current(Product::ShellWiz);
    ui.label(egui::RichText::new(heading).size(12.0).color(colors.muted));
    let events = of_day(&loaded.events, day, now);
    if events.is_empty() {
        ui.label(
            egui::RichText::new("No events")
                .size(12.5)
                .color(colors.muted),
        );
    }
    egui::ScrollArea::vertical()
        .id_salt("events-of-day")
        .max_height(MOST_HIGH)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (event, over) in events {
                let size = vec2(ui.available_width(), ROW);
                let (row, response) = ui.allocate_exact_size(size, Sense::hover());
                let bar = egui::Rect::from_min_size(row.min + vec2(0.0, 3.0), vec2(3.0, ROW - 6.0));
                ui.painter().rect_filled(bar, 1.5, color(event));
                let ink = if over { colors.muted } else { colors.text };
                let time = when(event, day, twelve);
                let font = fonts::font(ui.ctx(), 11.0, fonts::REGULAR);
                let at = pos2(row.left() + 10.0, row.center().y);
                let time = ui
                    .painter()
                    .text(at, Align2::LEFT_CENTER, time, font, colors.muted);
                let left = time.right().max(row.left() + TIMES) + 8.0;
                let mut job = egui::text::LayoutJob::simple_singleline(
                    event.title.clone(),
                    fonts::font(ui.ctx(), 12.5, fonts::REGULAR),
                    ink,
                );
                job.wrap.max_width = row.right() - left;
                job.wrap.max_rows = 1;
                job.wrap.break_anywhere = true;
                let title = ui.painter().layout_job(job);
                let at = pos2(left, row.center().y - title.size().y / 2.0);
                ui.painter().galley(at, title, ink);
                response.on_hover_text(&event.title);
            }
        });
    if let Some(problem) = loaded.problem {
        crate::center::warning(ui, problem);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(start: i64, end: i64) -> Event {
        Event {
            start,
            end,
            all_day: false,
            title: String::new(),
            color: None,
        }
    }

    #[test]
    fn what_is_over_today_comes_last() {
        let events = [event(100, 200), event(300, 400), event(DAY + 5, DAY + 6)];
        let found = of_day(&events, 0, 250);
        let starts: Vec<_> = found
            .iter()
            .map(|(event, over)| (event.start, *over))
            .collect();
        assert_eq!(starts, [(300, false), (100, true)]);
    }

    #[test]
    fn times_of_events_over_midnight() {
        let night = event(23 * 3600, DAY + 3600);
        assert_eq!(when(&night, 0, false), "23:00");
        assert_eq!(when(&night, 1, false), "Until 01:00");
        assert_eq!(when(&event(3600, 7200), 0, false), "01:00 – 02:00");
        assert_eq!(when(&event(0, 3 * DAY), 1, false), "All day");
    }
}
