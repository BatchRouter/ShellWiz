//! How the date below the clock is written.
use crate::{
    clock::{self, DateStyle, Word, date},
    model::Appearance,
};
use eframe::egui::{ComboBox, Ui};
use wiz_ui::{Button, Icon};

/// Where a pattern of one's own begins.
const FIRST: &str = "dddd d MMMM";

pub fn rows(ui: &mut Ui, look: &mut Appearance) {
    let now = shellwiz::native::local_time();
    let week = clock::week_of(ui.ctx(), now);
    let name = |style: DateStyle| match style.pattern() {
        Some(pattern) => date::write(pattern, now, week),
        None => "My own".into(),
    };
    crate::center::row(ui, "How the date looks", "", |ui| {
        ComboBox::from_id_salt("date-style")
            .selected_text(name(look.date_style))
            .show_ui(ui, |ui| {
                for style in DateStyle::ALL {
                    ui.selectable_value(&mut look.date_style, style, name(style));
                }
            });
    });
    crate::center::question(ui, "own date", look.date_style == DateStyle::Own, |ui| {
        own(ui, look, now, week);
    });
}

/// The pattern, and a button for each part it can have.
fn own(ui: &mut Ui, look: &mut Appearance, now: shellwiz::LocalTime, week: i64) {
    if look.date_style != DateStyle::Own {
        return;
    }
    // An empty field is what somebody has while they write another one.
    let fresh = ui.make_persistent_id("own date begun");
    if look.date_own == Word::NONE && !ui.data(|data| data.get_temp(fresh).unwrap_or(false)) {
        look.date_own = Word::new(FIRST).unwrap_or(Word::NONE);
    }
    ui.data_mut(|data| data.insert_temp(fresh, true));
    let mut pattern = look.date_own.text().unwrap_or_default().to_owned();
    ui.horizontal_wrapped(|ui| {
        for part in date::PARTS {
            let example = date::write(part, now, week);
            let add = Button::secondary(Icon::Plus, &example);
            if ui.add(add).on_hover_text(part).clicked() {
                if !pattern.is_empty() && !pattern.ends_with([' ', '/', '-', '.']) {
                    pattern.push(' ');
                }
                pattern += part;
            }
        }
    });
    ui.horizontal(|ui| {
        wiz_ui::text_edit(ui, &mut pattern)
            .hint_text(FIRST)
            .desired_width(260.)
            .show(ui);
        ui.label(date::write(&pattern, now, week));
    });
    crate::center::muted(ui, "Put words of your own between ' and '.");
    // One that is too long stays as it was.
    if let Some(word) = Word::new(&pattern) {
        look.date_own = word;
    }
}
