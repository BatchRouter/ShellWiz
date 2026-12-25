//! Clock, date and time zone.
use super::Shown;
use crate::sketch::{self, Part};
use eframe::egui::Ui;
use wiz_ui::settings::settings_card;

pub const PAGE: super::Page = super::Page {
    id: "clock",
    title: "Date & time",
    words: "clock taskbar time zone timezone city format 12 24 hours date automatic internet ntp",
    rows: if cfg!(target_os = "linux") {
        &["Show date", "Set the time automatically"]
    } else {
        &["Show date"]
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
    #[cfg(target_os = "linux")]
    {
        shown.state::<super::date_time::DateTime>().show(ui);
        shown.options(ui);
    }
}
