//! Taskbar clock text.
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui::{Align2, Context, Painter, Rect, Stroke, StrokeKind, vec2};
use shellwiz::LocalTime;
use wiz_ui::{Product, fonts};

use crate::{model::Appearance, tray::week};

pub mod date;
mod word;
pub use date::DateStyle;
pub use word::Word;

const DAY: i64 = 86_400;

/// The time, short date and long date shown by the taskbar.
pub fn text() -> (String, String, String) {
    let t = shellwiz::native::local_time();
    let day = date::DAYS[usize::from(t.weekday)];
    let month = date::MONTHS[usize::from(t.month) - 1];
    (
        format!("{:02}:{:02}", t.hour, t.minute),
        format!("{}, {} {}", &day[..3], t.day, &month[..3]),
        format!("{day}, {} {month}", t.day),
    )
}

/// `21:59` as `9:59 PM`.
pub fn twelve_hour(time: &str) -> String {
    let Some((hour, minutes)) = time.split_once(':') else {
        return time.into();
    };
    let Ok(hour) = hour.parse::<u32>() else {
        return time.into();
    };
    format!(
        "{}:{minutes} {}",
        (hour + 11) % 12 + 1,
        if hour < 12 { "AM" } else { "PM" }
    )
}

/// What the clock of the taskbar says, with the choices of its owner.
pub struct Face {
    pub time: String,
    pub date: String,
    /// The time and the city of the second clock.
    pub other: Option<(String, String)>,
    /// The time left of the timer that ends first.
    pub timer: Option<String>,
    seconds: bool,
}

/// `time` and `date` are what `text` gave, the time already in 12 or 24 hours.
pub fn face(ctx: &Context, time: &str, date: &str, look: &Appearance) -> Face {
    let now = shellwiz::native::local_time();
    let there = there(look.second_zone);
    let mut face = compose(time, date, look, now, week_of(ctx, now), there);
    face.timer = timer_left(ctx, look.clock_12h);
    face
}

/// Wakes the taskbar once a second while a timer runs, and only then.
#[cfg(target_os = "linux")]
fn timer_left(ctx: &Context, twelve: bool) -> Option<String> {
    use crate::timers;
    timers::use_12_hours(twelve);
    let left = timers::running()?;
    let part = timers::now_ms().rem_euclid(1000) as u64;
    ctx.request_repaint_after(std::time::Duration::from_millis(1000 - part));
    Some(timers::state::left(left))
}

#[cfg(not(target_os = "linux"))]
fn timer_left(_: &Context, _: bool) -> Option<String> {
    None
}

/// The number of the week, counted as in the calendar.
pub fn week_of(ctx: &Context, date: LocalTime) -> i64 {
    let day = week::day_number(date.year, date.month, date.day);
    week::number(day, week::rules(ctx))
}

/// The date as its owner wants it.
pub fn dated(look: &Appearance, now: LocalTime, week: i64) -> String {
    let Some(pattern) = look.date_style.pattern() else {
        return date::write(look.date_own.text().unwrap_or_default(), now, week);
    };
    let mut text = date::write(pattern, now, week);
    if look.show_weekday {
        text = format!("{}, {text}", date::write("ddd", now, week));
    }
    if look.week_number {
        text = format!("{text} · W{week}");
    }
    text
}

/// `there` is the time in the second zone, in seconds since 1970 over there.
fn compose(
    time: &str,
    date: &str,
    look: &Appearance,
    now: LocalTime,
    week: i64,
    there: Option<i64>,
) -> Face {
    let short = |hour: u16, minute: u16| {
        let text = format!("{hour:02}:{minute:02}");
        if look.clock_12h {
            twelve_hour(&text)
        } else {
            text
        }
    };
    // Hours, minutes and seconds come from one reading, so that they agree.
    let time = if look.clock_seconds {
        let text = short(now.hour, now.minute);
        let end = text.find(' ').unwrap_or(text.len());
        format!("{}:{:02}{}", &text[..end], now.second, &text[end..])
    } else {
        time.to_owned()
    };
    let date = if date.is_empty() {
        String::new()
    } else {
        dated(look, now, week)
    };
    let other = there.and_then(|there| {
        let city = city(look.second_zone)?;
        let day = match there.div_euclid(DAY) - days(now.year, now.month, now.day) {
            0 => "",
            1.. => " +1",
            _ => " -1",
        };
        let minutes = there.rem_euclid(DAY) / 60;
        let time = short((minutes / 60) as u16, (minutes % 60) as u16);
        Some((time, format!("{city}{day}")))
    });
    Face {
        time,
        date,
        other,
        timer: None,
        seconds: look.clock_seconds,
    }
}

/// Days from 1970 to a date.
fn days(year: i32, month: u16, day: u16) -> i64 {
    // Years from March have the leap day at the end.
    let months = i64::from(year) * 12 + i64::from(month) - 3;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12));
    let leaps = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    year * 365 + leaps + (153 * month + 2) / 5 + i64::from(day) - 1 - 719_468
}

/// `America/Buenos_Aires` as `Buenos Aires`.
pub fn city(zone: Word) -> Option<String> {
    Some(zone.text()?.rsplit('/').next()?.replace('_', " "))
}

/// The time in a zone. Its file is read beside the screen, once a minute.
fn there(zone: Word) -> Option<i64> {
    static KNOWN: Mutex<Option<(Word, i64, Option<i64>)>> = Mutex::new(None);
    let name = zone.text()?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.map_or(0, |time| time.as_secs() as i64);
    let mut known = KNOWN.lock().ok()?;
    let before = known.filter(|(of, ..)| *of == zone);
    let offset = before.and_then(|(.., offset)| offset);
    if before.is_none_or(|(_, minute, _)| minute != now / 60) {
        *known = Some((zone, now / 60, offset));
        let name = name.to_owned();
        std::thread::spawn(move || {
            let offset = crate::zones::offset(&name, now);
            if let Ok(mut known) = KNOWN.lock() {
                *known = Some((zone, now / 60, offset));
            }
        });
    }
    offset.map(|offset| now + offset)
}

/// The cities that a second clock can show, once they have been read.
pub fn places() -> Option<&'static [(String, String)]> {
    static PLACES: OnceLock<Vec<(String, String)>> = OnceLock::new();
    static READING: std::sync::Once = std::sync::Once::new();
    READING.call_once(|| {
        std::thread::spawn(|| PLACES.set(crate::zones::places()));
    });
    PLACES.get().map(Vec::as_slice)
}

const GAP: f32 = 14.0;
const SIGN_GAP: f32 = 8.0;

fn width_of(painter: &Painter, value: &str, size: f32, weight: f32) -> f32 {
    let font = fonts::font(painter.ctx(), size, weight);
    let color = wiz_ui::theme::current(Product::ShellWiz).text;
    painter
        .layout_no_wrap(value.to_owned(), font, color)
        .size()
        .x
}

impl Face {
    /// The widest that the time gets, so that running seconds move nothing.
    pub fn widest_time(&self) -> String {
        if !self.seconds {
            return self.time.clone();
        }
        let digit = |c: char| if c.is_ascii_digit() { '0' } else { c };
        self.time.chars().map(digit).collect()
    }

    /// The other clock on one line, for a bar with no room for two.
    fn line(&self) -> Option<String> {
        let (time, city) = self.other.as_ref()?;
        Some(format!("{time} {city}"))
    }

    /// The room of the timer's sign. Digits that change move nothing.
    pub fn timer_width(&self, painter: &Painter) -> f32 {
        let Some(timer) = &self.timer else {
            return 0.0;
        };
        let digit = |c: char| if c.is_ascii_digit() { '0' } else { c };
        let widest: String = timer.chars().map(digit).collect();
        width_of(painter, &widest, 11.5, fonts::LABEL).ceil() + 12.0 + SIGN_GAP
    }

    /// The room that the second clock takes beside the first one.
    pub fn other_width(&self, painter: &Painter, two_lines: bool) -> f32 {
        let Some((time, city)) = &self.other else {
            return 0.0;
        };
        let width = if two_lines {
            width_of(painter, time, 14.0, fonts::LABEL).max(width_of(
                painter,
                city,
                10.5,
                fonts::REGULAR,
            ))
        } else {
            let line = self.line().unwrap_or_default();
            width_of(painter, &line, 10.5, fonts::REGULAR)
        };
        width.ceil() + GAP
    }

    /// Draws the clock in its button, the second clock at the left.
    pub fn paint(&self, painter: &Painter, clock: Rect, two_lines: bool) {
        let colors = wiz_ui::theme::current(Product::ShellWiz);
        let put = |at, value: &str, size, weight, color| {
            let font = fonts::font(painter.ctx(), size, weight);
            painter.text(at, Align2::RIGHT_CENTER, value, font, color);
        };
        let right = clock.right_center() - vec2(9.0, 0.0);
        // Larger text needs its two lines farther apart.
        let text = crate::sizes::text(painter.ctx());
        let top = right - vec2(0.0, if two_lines { 7.5 * text } else { 0.0 });
        let bottom = right + vec2(0.0, 8.5 * text);
        put(top, &self.time, 14.0, fonts::LABEL, colors.text);
        if two_lines {
            put(bottom, &self.date, 10.5, fonts::REGULAR, colors.muted);
        }
        let taken = self.other_width(painter, two_lines) + self.timer_width(painter);
        if let Some(timer) = &self.timer {
            let width = self.timer_width(painter) - SIGN_GAP;
            let start = vec2(clock.left() + 9.0, clock.center().y - 9.0);
            let sign = Rect::from_min_size(start.to_pos2(), vec2(width, 18.0));
            painter.rect_stroke(
                sign,
                6.0,
                Stroke::new(1.0_f32, colors.accent),
                StrokeKind::Inside,
            );
            let font = fonts::font(painter.ctx(), 11.5, fonts::LABEL);
            let middle = Align2::CENTER_CENTER;
            painter.text(sign.center(), middle, timer, font, colors.accent);
        }
        let Some((time, city)) = &self.other else {
            return;
        };
        // The width of the first clock and the gap after the second one.
        let own = clock.width() - 18.0 - taken;
        let left = vec2(own + GAP, 0.0);
        if two_lines {
            put(top - left, time, 14.0, fonts::LABEL, colors.text);
            put(bottom - left, city, 10.5, fonts::REGULAR, colors.muted);
        } else {
            let line = self.line().unwrap_or_default();
            put(top - left, &line, 10.5, fonts::REGULAR, colors.muted);
        }
    }
}

#[cfg(test)]
mod tests;
