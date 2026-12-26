//! Clock, date and time zone.
use super::Shown;
use crate::sketch::{self, Part};
use eframe::egui::Ui;
use wiz_ui::settings::settings_card;

mod cities;
mod events_card;
mod second;
mod style;

pub const PAGE: super::Page = super::Page {
    id: "clock",
    title: "Date & time",
    words: "clock taskbar time zone timezone city format 12 24 hours date automatic internet ntp seconds weekday week number second world calendar cities own format year month events ics file reminder",
    rows: if cfg!(target_os = "linux") {
        &[
            "Show date",
            "How the date looks",
            "Show seconds",
            "Show the weekday",
            "Show the week number",
            "Second clock",
            "Week numbers in the calendar",
            "Other cities in the calendar",
            "Set the time automatically",
            "Remind me ten minutes before",
        ]
    } else {
        &[
            "Show date",
            "How the date looks",
            "Show seconds",
            "Show the weekday",
            "Show the week number",
            "Second clock",
            "Week numbers in the calendar",
        ]
    },
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    settings_card(
        ui,
        "Time format",
        Some("Choose how the taskbar and desktop display the time."),
        |ui| {
            #[cfg(target_os = "linux")]
            let before = shown.model.appearance.clock_12h;
            let look = &mut shown.model.appearance;
            sketch::switch_row(ui, "Show date", look, Part::Date, |look| {
                &mut look.show_date
            });
            crate::desktop::switch_row(ui, "Show seconds", &mut look.clock_seconds);
            ui.add_enabled_ui(look.show_date, |ui| style::rows(ui, look));
            // One's own way of writing it says these itself.
            let extras = look.show_date && look.date_style != crate::clock::DateStyle::Own;
            ui.add_enabled_ui(extras, |ui| {
                crate::desktop::switch_row(ui, "Show the weekday", &mut look.show_weekday);
                crate::desktop::switch_row(ui, "Show the week number", &mut look.week_number);
            });
            ui.horizontal_wrapped(|ui| {
                wiz_ui::radio_value(ui, &mut shown.model.appearance.clock_12h, true, "12 hours");
                wiz_ui::radio_value(ui, &mut shown.model.appearance.clock_12h, false, "24 hours");
            });
            #[cfg(target_os = "linux")]
            if before != shown.model.appearance.clock_12h {
                let twelve = shown.model.appearance.clock_12h;
                shown
                    .state::<super::date_time::DateTime>()
                    .use_12_hours(twelve);
            }
        },
    );
    second::card(ui, &mut shown.model.appearance.second_zone);
    cities::card(ui, &mut shown.model.appearance);
    shown.state::<events_card::Card>().show(ui);
    #[cfg(target_os = "linux")]
    {
        shown.state::<super::date_time::DateTime>().show(ui);
        shown.options(ui);
    }
}
