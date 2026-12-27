//! Which color temperature the displays have now, and the table that gives it.
//! Only numbers: the shell and the window manager both read this file.

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

/// The color temperature of a display that is left alone.
pub const DAY: u16 = 6500;
/// Seconds from no tint to the whole of it, by the schedule.
const RAMP: f64 = 1800.0;
/// After a press of a switch, and after the clock has jumped.
const PRESS: Duration = Duration::from_secs(1);
const DAYS: i64 = 86_400;
/// Smaller steps than this are the schedule at work, which needs no fading.
const STEP: u16 = 150;
/// A preview that is not renewed ends, also when whoever asked is gone.
pub const PREVIEW: Duration = Duration::from_secs(10);
/// Without a known place, "sunset to sunrise" means these hours.
const EVENING: u16 = 18 * 60;
const MORNING: u16 = 6 * 60;

/// What the person chose.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Night {
    pub on: bool,
    /// From sunset to sunrise, and not between the two times.
    pub sunset: bool,
    /// Minutes after midnight, by the clock on the wall.
    pub from: u16,
    pub until: u16,
    /// In kelvin. Lower is warmer.
    pub warmth: u16,
    /// Seconds since 1970. Nights that started before this are left out.
    pub skip_until: i64,
    /// Latitude and longitude, which sunset and sunrise follow from.
    pub place: Option<(f64, f64)>,
    /// A warmth that is shown right now, whatever the time is.
    pub preview: Option<u16>,
}

impl Default for Night {
    fn default() -> Self {
        Self {
            on: false,
            sunset: true,
            from: 22 * 60,
            until: 7 * 60,
            warmth: 4000,
            skip_until: 0,
            place: None,
            preview: None,
        }
    }
}

/// Seconds since 1970 at which it starts and ends.
type Span = (f64, f64);

/// Sunrise and sunset of the day whose noon is `day` days after 1970, as in
/// the "sunrise equation". `None` when the sun does not rise that day.
fn daylight(day: i64, latitude: f64, longitude: f64) -> Option<Span> {
    // Days since noon on 1 January 2000.
    let mean_noon = (day - 10_957) as f64 - longitude / 360.0;
    let anomaly = (357.5291 + 0.985_600_28 * mean_noon)
        .rem_euclid(360.0)
        .to_radians();
    let center =
        1.9148 * anomaly.sin() + 0.02 * (2.0 * anomaly).sin() + 0.0003 * (3.0 * anomaly).sin();
    let ecliptic = (anomaly.to_degrees() + center + 282.9372)
        .rem_euclid(360.0)
        .to_radians();
    let transit = mean_noon + 0.0053 * anomaly.sin() - 0.0069 * (2.0 * ecliptic).sin();
    let noon = 946_728_000.0 + transit * DAYS as f64;
    let declination = (ecliptic.sin() * 23.4397_f64.to_radians().sin()).asin();
    let latitude = latitude.to_radians();
    let hour = ((-0.833_f64).to_radians().sin() - latitude.sin() * declination.sin())
        / (latitude.cos() * declination.cos());
    if hour > 1.0 {
        return None;
    }
    // Below -1 the sun does not set: the day is as long as it can be.
    let half = hour.max(-1.0).acos() / std::f64::consts::TAU * DAYS as f64;
    Some((noon - half, noon + half))
}

/// The nights around `now`, in order, those that touch each other as one.
fn nights(night: &Night, now: i64, offset: &impl Fn(i64) -> i64) -> Vec<Span> {
    let mut all: Vec<Span> = Vec::new();
    let today = now.div_euclid(DAYS);
    match night.place.filter(|_| night.sunset) {
        Some((latitude, longitude)) => {
            // Darkness is what is left between the days.
            let mut dark_since = ((today - 4) * DAYS) as f64;
            for day in today - 3..=today + 3 {
                if let Some((rise, set)) = daylight(day, latitude, longitude) {
                    // The midnight sun leaves no night worth a change.
                    if rise - dark_since > 60.0 {
                        all.push((dark_since, rise));
                    }
                    dark_since = set;
                }
            }
            let end = ((today + 5) * DAYS) as f64;
            if end - dark_since > 60.0 {
                all.push((dark_since, end));
            }
        }
        None => {
            let (from, until) = if night.sunset {
                (EVENING, MORNING)
            } else {
                (night.from, night.until)
            };
            let today = (now + offset(now)).div_euclid(DAYS);
            let moment = |day: i64, minute: u16| {
                let local = day * DAYS + i64::from(minute.min(24 * 60 - 1)) * 60;
                (local - offset(local - offset(local))) as f64
            };
            for day in today - 3..=today + 3 {
                // The same two times mean all day.
                let next = day + i64::from(until <= from);
                let span = (moment(day, from), moment(next, until));
                match all.last_mut() {
                    Some(last) if span.0 <= last.1 => last.1 = last.1.max(span.1),
                    _ => all.push(span),
                }
            }
        }
    }
    all.retain(|night_span| !skipped(night, now, night_span.0));
    all
}

fn skipped(night: &Night, now: i64, start: f64) -> bool {
    // Further ahead than two days, the clock was set back and it means nothing.
    night.skip_until <= now + 2 * DAYS && start < night.skip_until as f64
}

/// The color temperature that the schedule asks for now.
pub fn temperature(night: &Night, now: i64, offset: &impl Fn(i64) -> i64) -> u16 {
    if let Some(preview) = night.preview {
        return preview.clamp(1000, DAY);
    }
    if !night.on {
        return DAY;
    }
    let warm = |since: f64| ((now as f64 - since) / RAMP).clamp(0.0, 1.0);
    let level: f64 = nights(night, now, offset)
        .into_iter()
        .map(|(start, end)| warm(start) - warm(end))
        .sum();
    let warmth = night.warmth.clamp(1000, DAY);
    DAY - (f64::from(DAY - warmth) * level.clamp(0.0, 1.0)).round() as u16
}

/// What the schedule does next, for the person to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// It is night light now, until this moment.
    Until(i64),
    /// It starts at this moment.
    Starts(i64),
    /// For days there is no end, or no start.
    Stays,
}

pub fn turn(night: &Night, now: i64, offset: &impl Fn(i64) -> i64) -> Turn {
    let all = nights(night, now, offset);
    let far = |moment: f64| moment - now as f64 > (2 * DAYS) as f64;
    for (start, end) in all {
        if end <= now as f64 {
            continue;
        }
        let moment = if start <= now as f64 { end } else { start };
        return match () {
            _ if far(moment) => Turn::Stays,
            _ if start <= now as f64 => Turn::Until(end as i64),
            _ => Turn::Starts(start as i64),
        };
    }
    Turn::Stays
}

/// How soon the temperature is worth another look. `None` while nothing is on.
pub fn look_again(night: &Night, shown: u16) -> Option<Duration> {
    if night.preview.is_some() {
        return Some(PREVIEW);
    }
    if !night.on {
        return None;
    }
    let ramping = shown != DAY && shown != night.warmth;
    // Also the longest that a changed clock stays unnoticed.
    Some(Duration::from_secs(if ramping { 5 } else { 30 }))
}

/// Takes the displays from one temperature to another in a second, when
/// somebody pressed a switch or the clock jumped.
#[derive(Clone, Copy, Debug)]
pub struct Fade {
    pub shown: u16,
    going: Option<(u16, Instant)>,
}

impl Default for Fade {
    fn default() -> Self {
        Self {
            shown: DAY,
            going: None,
        }
    }
}

impl Fade {
    /// The temperature to show now, on the way to `wanted`. At once when
    /// `animate` is off, or when a hand holds the slider.
    pub fn step(&mut self, wanted: u16, now: Instant, animate: bool) -> u16 {
        if !animate {
            self.going = None;
            self.shown = wanted;
            return wanted;
        }
        if self.going.is_none() && self.shown.abs_diff(wanted) > STEP {
            self.going = Some((self.shown, now));
        }
        self.shown = match self.going {
            Some((from, since)) => {
                let part = now.saturating_duration_since(since).as_secs_f64() / PRESS.as_secs_f64();
                if part >= 1.0 {
                    self.going = None;
                    wanted
                } else {
                    let way = f64::from(wanted) - f64::from(from);
                    (f64::from(from) + way * part).round() as u16
                }
            }
            None => wanted,
        };
        self.shown
    }

    pub fn moving(&self) -> bool {
        self.going.is_some()
    }
}

/// The red, green and blue of white at a temperature, after Tanner Helland's
/// fit of black body colors.
fn white(kelvin: u16) -> [f64; 3] {
    let t = f64::from(kelvin.clamp(1000, DAY)) / 100.0;
    let green = 99.470_802_586_1 * t.ln() - 161.119_568_166_1;
    let blue = if t <= 19.0 {
        0.0
    } else {
        138.517_731_223_1 * (t - 10.0).ln() - 305.044_792_730_7
    };
    [255.0, green, blue].map(|part| part.clamp(0.0, 255.0))
}

/// What a display is told: red, green and blue for each step of brightness.
pub type Table = [Vec<u16>; 3];

/// The table of the color profile, with the tint on top of it. At day
/// temperature it is exactly the profile's own.
pub fn tint(profile: &Table, kelvin: u16) -> Table {
    if kelvin >= DAY {
        return profile.clone();
    }
    let (now, day) = (white(kelvin), white(DAY));
    std::array::from_fn(|channel| {
        let part = (now[channel] / day[channel]).min(1.0);
        let value = |value: &u16| (f64::from(*value) * part).round() as u16;
        profile[channel].iter().map(value).collect()
    })
}

#[cfg(test)]
#[path = "night/tests.rs"]
mod tests;
