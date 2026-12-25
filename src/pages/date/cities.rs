//! What the calendar of the taskbar shows besides the days.
use crate::model::Appearance;
#[cfg(target_os = "linux")]
use crate::{clock, desktop::colors, widgets::cities};
#[cfg(target_os = "linux")]
use eframe::egui::RichText;
use eframe::egui::Ui;
use wiz_ui::settings::settings_card;
#[cfg(target_os = "linux")]
use wiz_ui::{Button, Icon};

pub fn card(ui: &mut Ui, look: &mut Appearance) {
    let hint = cfg!(target_os = "linux")
        .then_some("The world clock on the desktop shows the same cities.");
    settings_card(ui, "Calendar of the taskbar", hint, |ui| {
        let weeks = "Week numbers in the calendar";
        crate::desktop::switch_row(ui, weeks, &mut look.calendar_weeks);
        #[cfg(target_os = "linux")]
        {
            let others = "Other cities in the calendar";
            crate::desktop::switch_row(ui, others, &mut look.calendar_cities);
            if look.calendar_cities {
                list(ui);
            }
        }
    });
}

#[cfg(target_os = "linux")]
fn list(ui: &mut Ui) {
    let Some(mut chosen) = cities::latest(ui.ctx()) else {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
        return;
    };
    let before = chosen.clone();
    let mut remove = None;
    for (at, city) in chosen.iter().enumerate().take(crate::tray::CITIES) {
        ui.horizontal(|ui| {
            ui.label(city);
            if ui.add(Button::secondary(Icon::Close, "Remove")).clicked() {
                remove = Some(at);
            }
        });
    }
    if let Some(at) = remove {
        chosen.remove(at);
    }
    if chosen.len() < crate::tray::CITIES {
        add(ui, &mut chosen);
    }
    if chosen != before {
        cities::set(chosen);
    }
}

#[cfg(target_os = "linux")]
fn add(ui: &mut Ui, chosen: &mut Vec<String>) {
    let id = ui.make_persistent_id("calendar city search");
    let mut query: String = ui.data_mut(|data| data.get_temp(id).unwrap_or_default());
    wiz_ui::text_edit(ui, &mut query)
        .hint_text("Add a city")
        .desired_width(ui.available_width().min(320.))
        .show(ui);
    if !query.trim().is_empty() {
        let muted = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).color(colors().muted));
        match clock::places() {
            None => {
                muted(ui, "Reading the list of cities.");
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(100));
            }
            Some(places) => {
                let found = super::second::matching(places, query.trim());
                if found.is_empty() {
                    muted(ui, "No city matches.");
                }
                for (city, _) in found.into_iter().take(6) {
                    let button = Button::secondary(Icon::Check, city);
                    if ui.add_enabled(!chosen.contains(city), button).clicked() {
                        chosen.push(city.clone());
                        query.clear();
                        break;
                    }
                }
            }
        }
    }
    ui.data_mut(|data| data.insert_temp::<String>(id, query));
}
