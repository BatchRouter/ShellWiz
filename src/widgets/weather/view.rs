//! How the card of the weather looks in each of its states.
use super::{
    Seen,
    data::{self, Age},
    places::{self, City},
    sign,
    store::Unit,
};
use crate::widgets::{chip, colors, layout::Size, short, words};
use eframe::egui::{self, Align2, Key, Painter, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use wiz_ui::{Button, Role, fonts};

const NAMED: &str = "Weather from MET Norway";
/// The same where there is less room. The service asks to be named wherever
/// its numbers are shown.
const NAMED_SHORT: &str = "MET Norway";

fn text(painter: &Painter, x: f32, y: f32, align: Align2, what: &str, size: f32, muted: bool) {
    let weight = if size > 16. {
        fonts::HEADING
    } else {
        fonts::REGULAR
    };
    let color = if muted { colors().muted } else { colors().text };
    let font = fonts::font(painter.ctx(), size, weight);
    painter.text(pos2(x, y), align, what, font, color);
}

pub fn named(painter: &Painter, rect: Rect) {
    let x = rect.center().x;
    let y = rect.bottom() - 11.;
    text(painter, x, y, Align2::CENTER_CENTER, NAMED, 10., true);
}

pub fn warning(painter: &Painter, rect: Rect, what: &str) {
    let at = pos2(rect.center().x, rect.bottom() - 9.);
    let font = fonts::font(painter.ctx(), 11., fonts::REGULAR);
    let width = rect.width() - 16.;
    short(
        painter,
        at,
        Align2::CENTER_CENTER,
        width,
        what,
        font,
        colors().text,
    );
}

/// The part of the card under its title.
fn body(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min + vec2(14., 32.), rect.max - vec2(14., 10.))
}

/// Whether the person says yes or not now.
pub fn question(ui: &mut Ui, rect: Rect) -> Option<bool> {
    let area = body(rect);
    let ask = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - 38.));
    words(
        ui.painter(),
        ask,
        "The place you choose is sent to met.no, the Norwegian weather service, about once an hour.",
        12.,
        colors().text,
    );
    let half = (area.width() - 8.) / 2.;
    let size = vec2(half.min(96.), 30.);
    let y = area.bottom() - 15.;
    let mut answer = None;
    for (yes, side, button) in [
        (true, -1., Button::new(Role::Primary, None, "Allow")),
        (false, 1., Button::new(Role::Secondary, None, "Not now")),
    ] {
        let at = pos2(area.center().x + side * (size.x / 2. + 4.), y);
        if ui.put(Rect::from_center_size(at, size), button).clicked() {
            answer = Some(yes);
        }
    }
    answer
}

/// Whether the person wants to be asked again.
pub fn off(ui: &mut Ui, rect: Rect) -> bool {
    let area = body(rect);
    let above = Rect::from_min_max(area.min, pos2(area.right(), area.bottom() - 38.));
    let said = "The weather is off. Nothing is sent.";
    words(ui.painter(), above, said, 13., colors().muted);
    let place = Rect::from_center_size(pos2(area.center().x, area.bottom() - 18.), vec2(110., 30.));
    let button = Button::new(Role::Secondary, None, "Turn on");
    ui.put(place, button).clicked()
}

/// The field for the city, and what matches what is typed.
pub fn search(ui: &mut Ui, rect: Rect, size: Size, typed: &mut String) -> Option<City> {
    let area = body(rect);
    let field = Rect::from_min_size(area.min, vec2(area.width(), 30.));
    let mut child = ui.new_child(UiBuilder::new().max_rect(field).id_salt("city"));
    let answer = wiz_ui::text_edit(&child, typed)
        .hint_text("Search for a city")
        .char_limit(40)
        .desired_width(area.width())
        .show(&mut child)
        .response;
    let most = match size {
        Size::Small => 2,
        Size::Medium => 4,
        Size::Large => 7,
    };
    let found = places::search(typed, most);
    let entered = answer.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    let mut chosen = found.first().filter(|_| entered).cloned();
    for (index, city) in found.iter().enumerate() {
        let top = field.bottom() + 4. + index as f32 * 24.;
        let row = Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), 24.));
        let hit = ui.interact(
            row,
            ui.id().with(("found", &city.zone, index)),
            Sense::click(),
        );
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &city.name));
        if hit.hovered() {
            ui.painter().rect_filled(row, 6, colors().hover);
        }
        let x = row.left() + 8.;
        let y = row.center().y;
        text(
            ui.painter(),
            x,
            y,
            Align2::LEFT_CENTER,
            &city.name,
            13.,
            false,
        );
        // Cities of one name are told apart by their part of the world.
        let part = city.zone.split('/').next().unwrap_or_default();
        if size != Size::Small {
            let x = row.right() - 8.;
            text(ui.painter(), x, y, Align2::RIGHT_CENTER, part, 11., true);
        }
        if hit.clicked() {
            chosen = Some(city.clone());
        }
    }
    if found.is_empty() && !typed.trim().is_empty() {
        let none = Rect::from_min_size(
            pos2(area.left(), field.bottom() + 4.),
            vec2(area.width(), 40.),
        );
        words(ui.painter(), none, "No city matches.", 12., colors().muted);
    } else if found.is_empty() && size != Size::Small {
        let below = Rect::from_min_size(
            pos2(area.left(), field.bottom() + 6.),
            vec2(area.width(), 34.),
        );
        let how = "Or type a place as 59.33, 18.07";
        words(ui.painter(), below, how, 11., colors().muted);
    }
    chosen
}

/// The unit of the temperature, at the bottom of the card.
pub fn units(ui: &mut Ui, rect: Rect, unit: Unit) -> Option<Unit> {
    let bottom = if rect.height() > 250. { 46. } else { 34. };
    let width = (rect.width() - 24.) / 3.;
    let mut chosen = None;
    for (index, (value, label)) in [
        (Unit::Region, "Auto"),
        (Unit::Celsius, "°C"),
        (Unit::Fahrenheit, "°F"),
    ]
    .into_iter()
    .enumerate()
    {
        let at = pos2(
            rect.left() + 12. + index as f32 * width,
            rect.bottom() - bottom,
        );
        if chip(
            ui,
            Rect::from_min_size(at, vec2(width - 4., 24.)),
            label,
            unit == value,
        ) {
            chosen = Some(value);
        }
    }
    chosen
}

/// The offset of this computer from UTC, in quarters of an hour.
fn own_offset(utc: i64) -> i64 {
    let local = shellwiz::native::local_time();
    let shown = i64::from(local.hour) * 3600 + i64::from(local.minute) * 60;
    nearest_offset(shown - utc.rem_euclid(86_400))
}

/// The difference between two clocks, without the days between them.
fn nearest_offset(difference: i64) -> i64 {
    let quarters = (difference + 450).div_euclid(900);
    // Zones go from 12 hours behind to 14 ahead.
    ((quarters + 48).rem_euclid(96) - 48) * 900
}

fn hour_of(time: i64, offset: i64, twelve: bool) -> String {
    let minutes = (time + offset).rem_euclid(86_400) / 60;
    let text = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    if twelve {
        crate::clock::twelve_hour(&text)
    } else {
        text
    }
}

pub fn forecast(
    painter: &Painter,
    rect: Rect,
    size: Size,
    seen: &Seen,
    asking: bool,
    twelve: bool,
) {
    let now = super::now();
    let offset = seen.offset.unwrap_or_else(|| own_offset(now as i64));
    let nothing = |what: &str| words(painter, body(rect), what, 12., colors().muted);
    let Some(cached) = seen.cached.as_ref().filter(|c| !c.hours.is_empty()) else {
        let what = match &seen.cached {
            Some(cached) if cached.no_tool => "This computer has no tool to fetch the weather.",
            Some(_) if !asking => "The weather could not be fetched.",
            _ => "Fetching the weather.",
        };
        return nothing(what);
    };
    let age = data::age(cached, now);
    let answered = hour_of(cached.answered as i64, offset, twelve);
    if age == Age::Gone {
        return nothing(&format!("Nothing new since {answered}."));
    }
    let hours = data::from(&cached.hours, now as i64);
    let Some(current) = hours.first() else {
        return;
    };
    let temperature = |celsius| data::degrees(celsius, seen.fahrenheit);
    let as_of = (age == Age::Old).then(|| format!("As of {answered}"));
    let top = rect.top();
    let left = rect.left() + 17.;
    let drawing = |x: f32, y: f32, side: f32, symbol: &str| {
        let place = Rect::from_center_size(pos2(x, y), vec2(side, side));
        sign::paint(painter, place, symbol);
    };
    let degrees = temperature(current.temperature);
    if size == Size::Small {
        drawing(rect.left() + 50., top + 76., 62., &current.symbol);
        let x = rect.left() + 134.;
        text(
            painter,
            x,
            top + 76.,
            Align2::CENTER_CENTER,
            &degrees,
            32.,
            false,
        );
        let below = match as_of {
            Some(as_of) => format!("{as_of}, {NAMED_SHORT}"),
            None => NAMED_SHORT.to_owned(),
        };
        let x = rect.center().x;
        let y = top + 134.;
        text(painter, x, y, Align2::CENTER_CENTER, &below, 11., true);
        return;
    }
    drawing(left + 26., top + 62., 52., &current.symbol);
    text(
        painter,
        left + 66.,
        top + 62.,
        Align2::LEFT_CENTER,
        &degrees,
        32.,
        false,
    );
    if let Some(as_of) = &as_of {
        let x = rect.right() - 17.;
        text(
            painter,
            x,
            top + 62.,
            Align2::RIGHT_CENTER,
            as_of,
            11.,
            true,
        );
    }
    if size == Size::Medium {
        let x = rect.right() - 17.;
        let y = top + 20.;
        text(painter, x, y, Align2::RIGHT_CENTER, NAMED_SHORT, 11., true);
    }
    let count = if size == Size::Medium { 4 } else { 6 };
    let width = (rect.width() - 20.) / count as f32;
    for (index, hour) in hours.iter().skip(1).take(count).enumerate() {
        let x = rect.left() + 10. + (index as f32 + 0.5) * width;
        let at = hour_of(hour.time, offset, twelve);
        text(
            painter,
            x,
            top + 108.,
            Align2::CENTER_CENTER,
            &at,
            11.,
            true,
        );
        drawing(x, top + 138., 30., &hour.symbol);
        let value = temperature(hour.temperature);
        text(
            painter,
            x,
            top + 170.,
            Align2::CENTER_CENTER,
            &value,
            13.,
            false,
        );
    }
    if size != Size::Large {
        return;
    }
    let days = data::coming_days(&cached.hours, offset, now as i64, 3);
    for (index, day) in days.iter().enumerate() {
        let y = top + 208. + index as f32 * 32.;
        // 1 January 1970 was a Thursday.
        let name = crate::tray::WEEKDAYS[(day.day + 3).rem_euclid(7) as usize];
        text(painter, left, y, Align2::LEFT_CENTER, name, 13., false);
        drawing(rect.center().x + 20., y, 28., &day.symbol);
        let range = format!("{} to {}", temperature(day.low), temperature(day.high));
        let x = rect.right() - 17.;
        text(painter, x, y, Align2::RIGHT_CENTER, &range, 12., true);
    }
    named(painter, rect);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clocks_differ_by_a_zone_and_not_by_a_day() {
        assert_eq!(nearest_offset(3600 - 7), 3600);
        assert_eq!(nearest_offset(-23 * 3600), 3600);
        assert_eq!(nearest_offset(13 * 3600), 13 * 3600 - 86_400);
        assert_eq!(hour_of(23 * 3600, 2 * 3600, false), "01:00");
    }
}
