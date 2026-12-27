//! The system clock: automatic time, the time zone and setting it by hand.
#[path = "../linux/pages/date_time.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::{DragValue, Ui};
use native::Status;
use shellwiz::LocalTime;
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

const READ_INTERVAL: Duration = Duration::from_secs(5);
const MOST_ZONES: usize = 8;

#[derive(Default)]
pub struct DateTime {
    status: Option<Result<Status, String>>,
    read: Job<(Result<Status, String>, Vec<String>)>,
    last_read: Option<Instant>,
    change: Job<Result<(), String>>,
    error: Option<String>,
    zones: Vec<String>,
    search: String,
    /// The time being typed. `None` until a field is changed.
    manual: Option<LocalTime>,
}

impl DateTime {
    /// Other apps and the lock screen follow the clock of the taskbar.
    pub fn use_12_hours(&self, on: bool) {
        // A click in a test must not change the desktop it runs on.
        if !cfg!(test) {
            std::thread::spawn(move || native::use_12_hours(on));
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        if let Some((status, zones)) = self.read.finished() {
            self.status = Some(status);
            if !zones.is_empty() {
                self.zones = zones;
            }
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.last_read = None;
        }
        if !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            let zones = self.zones.is_empty();
            self.read.start(ui, move || {
                (
                    native::read(),
                    if zones { native::zones() } else { Vec::new() },
                )
            });
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);

        let status = match &self.status {
            Some(Ok(status)) => status.clone(),
            // The format above still works without the service.
            Some(Err(error)) => return center::caution(ui, error),
            None => return center::waiting(ui, "Reading the system clock"),
        };
        if self.change.busy() {
            center::waiting(ui, "Waiting for the system. It may ask for your password.");
        } else if let Some(error) = &self.error {
            center::failed(ui, error);
        }
        ui.add_enabled_ui(!self.change.busy(), |ui| {
            self.clock(ui, &status);
            self.zone(ui, &status);
        });
    }

    fn clock(&mut self, ui: &mut Ui, status: &Status) {
        settings_card(ui, "Date and time", None, |ui| {
            let mut automatic = status.automatic;
            if status.can_sync {
                crate::desktop::switch_row(ui, "Set the time automatically", &mut automatic);
                if automatic != status.automatic {
                    self.manual = None;
                    self.change
                        .start(ui, move || native::set_automatic(automatic));
                }
            }
            if status.automatic {
                center::muted(
                    ui,
                    if status.synchronized {
                        "The clock is in step with internet time."
                    } else {
                        "Waiting for an internet time server."
                    },
                );
                return;
            }
            let now = shellwiz::native::local_time();
            let mut time = draft(&mut self.manual, now, |time| fields(ui, time));
            ui.horizontal(|ui| {
                if ui
                    .add(Button::primary(Icon::Check, "Set the clock"))
                    .clicked()
                {
                    time.second = 0;
                    self.manual = None;
                    self.change.start(ui, move || native::set_time(time));
                }
                if ui
                    .add(Button::secondary(Icon::Refresh, "Use the current time"))
                    .clicked()
                {
                    self.manual = None;
                }
            });
        });
    }

    fn zone(&mut self, ui: &mut Ui, status: &Status) {
        settings_card(ui, "Time zone", None, |ui| {
            let (city, region) = place(&status.zone);
            center::row(ui, &city, &region, |_| {});
            wiz_ui::text_edit(ui, &mut self.search)
                .hint_text("Search for a city to change it")
                .desired_width(ui.available_width().min(320.))
                .show(ui);
            let query = self.search.trim();
            if query.is_empty() {
                return;
            }
            let found: Vec<_> = matching(&self.zones, query).take(MOST_ZONES + 1).collect();
            if found.is_empty() {
                center::muted(
                    ui,
                    "No city matches. Try a larger city in the same time zone.",
                );
            }
            let mut chosen = None;
            for zone in found.iter().take(MOST_ZONES) {
                let (city, region) = place(zone);
                if center::row(ui, &city, &region, |ui| {
                    ui.add_enabled(
                        **zone != status.zone,
                        Button::secondary(Icon::Check, "Use this"),
                    )
                    .clicked()
                }) {
                    chosen = Some((*zone).clone());
                }
            }
            if found.len() > MOST_ZONES {
                center::muted(ui, "Type more of the name to see fewer cities.");
            }
            if let Some(zone) = chosen {
                self.search.clear();
                // A time typed in the old zone would set the clock wrong.
                self.manual = None;
                self.change.start(ui, move || native::set_zone(&zone));
            }
        });
    }
}

/// The fields show the clock until someone changes one of them.
fn draft(
    manual: &mut Option<LocalTime>,
    now: LocalTime,
    edit: impl FnOnce(&mut LocalTime),
) -> LocalTime {
    let shown = manual.unwrap_or(now);
    let mut time = shown;
    edit(&mut time);
    if time != shown {
        *manual = Some(time);
    }
    time
}

fn fields(ui: &mut Ui, time: &mut LocalTime) {
    ui.horizontal_wrapped(|ui| {
        ui.label("Date");
        ui.add(DragValue::new(&mut time.year).range(2000..=2100))
            .on_hover_text("Year");
        ui.add(DragValue::new(&mut time.month).range(1..=12))
            .on_hover_text("Month");
        let days = month_days(time.year, time.month);
        time.day = time.day.min(days);
        ui.add(DragValue::new(&mut time.day).range(1..=days))
            .on_hover_text("Day");
        ui.add_space(10.);
        ui.label("Time");
        for (value, last, name) in [
            (&mut time.hour, 23, "Hour"),
            (&mut time.minute, 59, "Minute"),
        ] {
            ui.add(
                DragValue::new(value)
                    .range(0..=last)
                    .custom_formatter(|n, _| format!("{n:02}")),
            )
            .on_hover_text(name);
        }
    });
}

fn month_days(year: i32, month: u16) -> u16 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `America/Argentina/Buenos_Aires` as a city and its region.
fn place(zone: &str) -> (String, String) {
    let zone = zone.replace('_', " ");
    match zone.rsplit_once('/') {
        Some((region, city)) => (city.to_owned(), region.replace('/', ", ")),
        None => (zone, String::new()),
    }
}

/// Zones with every typed word, and those whose city starts with it first.
fn matching<'a>(zones: &'a [String], query: &str) -> impl Iterator<Item = &'a String> {
    let query = query.to_lowercase().replace('_', " ");
    let mut found: Vec<_> = zones
        .iter()
        .filter_map(|zone| {
            let name = zone.to_lowercase().replace('_', " ");
            let words = query.split_whitespace().all(|word| name.contains(word));
            let city = name.rsplit('/').next().unwrap_or_default();
            words.then_some((!city.starts_with(&query), zone))
        })
        .collect();
    found.sort_by_key(|(later, _)| *later);
    found.into_iter().map(|(_, zone)| zone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_city_search_finds_the_city_before_other_matches() {
        let zones = [
            "America/New_York",
            "America/North_Dakota/New_Salem",
            "Europe/Paris",
        ]
        .map(String::from);
        let names = |query| matching(&zones, query).cloned().collect::<Vec<_>>();
        assert_eq!(names("new y"), ["America/New_York"]);
        assert_eq!(names("paris europe"), ["Europe/Paris"]);
        assert_eq!(names("dakota"), ["America/North_Dakota/New_Salem"]);
        assert!(names("atlantis").is_empty());
        assert_eq!(
            place("America/North_Dakota/New_Salem"),
            ("New Salem".into(), "America, North Dakota".into())
        );
        assert_eq!(place("UTC"), ("UTC".into(), String::new()));
    }

    #[test]
    fn only_a_changed_time_stops_following_the_clock() {
        let at = |minute| LocalTime {
            minute,
            ..Default::default()
        };
        let mut manual = None;
        assert_eq!(draft(&mut manual, at(1), |_| {}), at(1));
        assert_eq!(draft(&mut manual, at(2), |_| {}), at(2));
        assert_eq!(manual, None);
        draft(&mut manual, at(3), |time| time.day = 9);
        assert_eq!(draft(&mut manual, at(4), |_| {}).minute, 3);
    }

    #[test]
    fn february_has_its_leap_days() {
        assert_eq!(month_days(2024, 2), 29);
        assert_eq!(month_days(2026, 2), 28);
        assert_eq!(month_days(2000, 2), 29);
        assert_eq!(month_days(2100, 2), 28);
        assert_eq!(month_days(2026, 11), 30);
    }
}
