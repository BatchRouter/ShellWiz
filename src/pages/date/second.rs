//! The choice of a second clock in the taskbar.
use crate::{clock, clock::Word, desktop::colors};
use eframe::egui::{self, RichText, Ui};
use wiz_ui::{Button, Icon, settings::settings_card};

const MOST: usize = 6;

pub fn card(ui: &mut Ui, zone: &mut Word) {
    let hint = "The time in one more city, beside the clock of the taskbar.";
    settings_card(ui, "Second clock", Some(hint), |ui| {
        let top = ui.next_widget_position();
        if let Some(city) = clock::city(*zone) {
            ui.horizontal(|ui| {
                ui.label(city);
                if ui.add(Button::secondary(Icon::Close, "Remove")).clicked() {
                    *zone = Word::NONE;
                }
            });
        }
        let id = ui.make_persistent_id("second clock search");
        let mut query: String = ui.data_mut(|data| data.get_temp(id).unwrap_or_default());
        wiz_ui::text_edit(ui, &mut query)
            .hint_text("Search for a city")
            .desired_width(ui.available_width().min(320.))
            .show(ui);
        if !query.trim().is_empty() && found_rows(ui, query.trim(), zone) {
            query.clear();
        }
        ui.data_mut(|data| data.insert_temp(id, query));
        let area = egui::Rect::from_min_max(top, ui.min_rect().right_bottom());
        crate::mark::show(ui, "", "Second clock", area);
    });
}

/// The cities that match. True when one was taken.
fn found_rows(ui: &mut Ui, query: &str, zone: &mut Word) -> bool {
    let muted = |ui: &mut Ui, text: &str| ui.label(RichText::new(text).color(colors().muted));
    let Some(places) = clock::places() else {
        muted(ui, "Reading the list of cities.");
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(100));
        return false;
    };
    let found = matching(places, query);
    if found.is_empty() {
        muted(
            ui,
            "No city matches. Try a larger city in the same time zone.",
        );
    }
    let mut taken = false;
    for (city, name) in found.iter().take(MOST) {
        ui.horizontal(|ui| {
            let label = format!("{city} ({})", name.replace('_', " "));
            if ui.add(Button::secondary(Icon::Check, &label)).clicked()
                && let Some(chosen) = Word::new(name)
            {
                *zone = chosen;
                taken = true;
            }
        });
    }
    if found.len() > MOST {
        muted(ui, "Type more of the name to see fewer cities.");
    }
    taken
}

/// Cities with the typed text, and those that start with it first.
pub(super) fn matching<'a>(
    places: &'a [(String, String)],
    query: &str,
) -> Vec<&'a (String, String)> {
    let query = query.to_lowercase();
    let mut found: Vec<_> = places
        .iter()
        .filter(|(city, _)| city.to_lowercase().contains(&query))
        .collect();
    found.sort_by_key(|(city, _)| !city.to_lowercase().starts_with(&query));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_city_that_starts_with_the_text_comes_first() {
        let places: Vec<_> = [
            ("Antananarivo", "Indian/Antananarivo"),
            ("Tokyo", "Asia/Tokyo"),
            ("Riga", "Europe/Riga"),
        ]
        .map(|(city, zone)| (city.to_owned(), zone.to_owned()))
        .into();
        let names: Vec<_> = matching(&places, "ri")
            .iter()
            .map(|(city, _)| city.as_str())
            .collect();
        assert_eq!(names, ["Riga", "Antananarivo"]);
    }
}
