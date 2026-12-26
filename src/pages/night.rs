//! The night light on the page Display, where no service of the system has one.
use super::Shown;
use crate::{center, night, night::Turn, night_light};
use eframe::egui::{DragValue, Ui, WidgetInfo};
use wiz_ui::{Button, Icon, Slider, settings::settings_card};

pub fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    night_light::start(ui.ctx());
    let Some(view) = night_light::view() else {
        return;
    };
    let twelve = shown.model.appearance.clock_12h;
    let mut chosen = view.night;
    settings_card(ui, "Night light", None, |ui| {
        center::row(ui, "Warmer colors at night", "", |ui| {
            center::switch(ui, &mut chosen.on, "Warmer colors at night");
        });
        center::row(ui, "When", "", |ui| {
            ui.selectable_value(&mut chosen.sunset, false, "At set times");
            ui.selectable_value(&mut chosen.sunset, true, "From sunset to sunrise");
        });
        if !chosen.sunset {
            time(ui, "From", &mut chosen.from, twelve);
            time(ui, "To", &mut chosen.until, twelve);
        }
        center::row(ui, "Warmth", "Lower is warmer.", |ui| {
            let mut kelvin = f64::from(chosen.warmth);
            let range = f64::from(night_light::WARMEST)..=6000.0;
            let slider = Slider::new(&mut kelvin, range)
                .step(100.0)
                .width(144.)
                .unit(" K");
            let slider = ui.add(slider);
            slider.widget_info(|| WidgetInfo::slider(true, kelvin, "Warmth"));
            chosen.warmth = kelvin.round() as u16;
            // Seen on the display for as long as the hand is on it.
            chosen.preview = slider.dragged().then_some(chosen.warmth);
        });
        status(ui, &view, &mut chosen, twelve);
        if let Some(unable) = view.unable {
            center::warning(ui, unable);
        }
    });
    // A new choice ends "until tomorrow".
    if chosen.on && !view.night.on {
        chosen.skip_until = 0;
    }
    if chosen != view.night {
        night_light::set(chosen);
    }
}

fn status(ui: &mut Ui, view: &night_light::View, chosen: &mut night::Night, twelve: bool) {
    if !view.night.on {
        return;
    }
    let skipped = view.night.skip_until > 0 && !view.warm;
    let text = sentence(view.turn, view.warm, view.offset, skipped, twelve);
    ui.horizontal_wrapped(|ui| {
        center::muted(ui, &text);
        match view.turn {
            Turn::Until(end) if view.warm => {
                if ui
                    .add(Button::quiet(Icon::Moon, "Off until tomorrow"))
                    .clicked()
                {
                    chosen.skip_until = end;
                }
            }
            _ if skipped => {
                if ui.add(Button::quiet(Icon::Moon, "Turn on again")).clicked() {
                    chosen.skip_until = 0;
                }
            }
            _ => {}
        }
    });
}

/// What is said about now and next.
fn sentence(turn: Turn, warm: bool, offset: i64, skipped: bool, twelve: bool) -> String {
    let clock = |moment: i64| crate::civil::clock_text(moment + offset, twelve);
    match turn {
        Turn::Until(end) => format!("On until {}.", clock(end)),
        Turn::Starts(start) if skipped => format!("Off until {}.", clock(start)),
        Turn::Starts(start) => format!("Starts at {}.", clock(start)),
        Turn::Stays if warm => "On all day for now.".into(),
        Turn::Stays => "Off for now.".into(),
    }
}

fn time(ui: &mut Ui, label: &str, minutes: &mut u16, twelve: bool) {
    center::row(ui, label, "", |ui| {
        let text = move |minutes: f64| crate::civil::clock_text(minutes as i64 * 60, twelve);
        let drag = DragValue::new(minutes)
            .range(0..=24 * 60 - 1)
            .speed(5.0)
            .custom_formatter(move |value, _| text(value))
            .custom_parser(minutes_of);
        let answer = ui.add(drag);
        answer
            .widget_info(|| WidgetInfo::labeled(eframe::egui::WidgetType::DragValue, true, label));
    });
}

/// `22:30`, `22.30` or `22`, as minutes after midnight.
fn minutes_of(text: &str) -> Option<f64> {
    let (hour, minute) = text
        .trim()
        .split_once([':', '.'])
        .unwrap_or((text.trim(), "0"));
    let hour: u16 = hour.parse().ok().filter(|hour| *hour < 24)?;
    let minute: u16 = minute.parse().ok().filter(|minute| *minute < 60)?;
    Some(f64::from(hour * 60 + minute))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_change_is_said_by_the_clock_on_the_wall() {
        let six = 5 * 3600;
        assert_eq!(
            sentence(Turn::Until(six), true, 3600, false, false),
            "On until 06:00."
        );
        assert_eq!(
            sentence(Turn::Starts(six), false, 0, true, false),
            "Off until 05:00."
        );
        assert_eq!(
            sentence(Turn::Stays, true, 0, false, false),
            "On all day for now."
        );
    }

    #[test]
    fn a_time_is_read_as_people_write_it() {
        assert_eq!(minutes_of("22:30"), Some(1350.0));
        assert_eq!(minutes_of(" 7 "), Some(420.0));
        assert_eq!(minutes_of("24:00"), None);
        assert_eq!(minutes_of("soon"), None);
    }
}
