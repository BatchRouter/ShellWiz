//! What the weather service answers, and when it may be asked again. All of it
//! is calculation.
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Never more often than this.
pub const SOONEST: u64 = 30 * 60;
const USUAL: u64 = 3600;
/// An answer that claims to hold longer than this is not believed.
const LONGEST_HOLD: u64 = 6 * 3600;
const OLD: u64 = 2 * 3600;
const GONE: u64 = 6 * 3600;
const MOST: usize = 240;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Hour {
    /// Seconds since 1970.
    pub time: i64,
    /// Celsius.
    pub temperature: f32,
    /// The service's word for the weather, such as `lightrain_day`.
    pub symbol: String,
}

/// What is kept of one place: when it was asked about, and what it said.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Cached {
    pub lat: String,
    pub lon: String,
    pub asked: u64,
    pub answered: u64,
    pub expires: u64,
    /// Sent back to the service, which then only answers what is new.
    pub modified: Option<String>,
    pub hours: Vec<Hour>,
    /// There is no program here that can ask.
    pub no_tool: bool,
}

/// The first moment at which the service may be asked again.
pub fn next_ask(cached: Option<&Cached>, now: u64) -> u64 {
    let Some(cached) = cached else {
        return 0;
    };
    // The clock was set back, and waiting for it could take years.
    if cached.asked > now + 60 {
        return now;
    }
    let again = cached.asked + SOONEST;
    if cached.answered < cached.asked {
        return again;
    }
    let hold = cached.expires.min(cached.answered + LONGEST_HOLD);
    again.max(hold).max(cached.answered + USUAL)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Age {
    Fresh,
    /// The last answer is shown with its time.
    Old,
    /// Too old to show.
    Gone,
}

pub fn age(cached: &Cached, now: u64) -> Age {
    let passed = now.saturating_sub(cached.answered);
    if passed >= GONE {
        Age::Gone
    } else if passed >= OLD || cached.asked > cached.answered {
        Age::Old
    } else {
        Age::Fresh
    }
}

/// Two decimals, cut and not rounded: the service needs no more, and it says
/// less about where somebody is.
pub fn cut(degrees: f64) -> String {
    let long = format!("{degrees:.8}");
    let end = long.find('.').map_or(long.len(), |point| point + 3);
    long[..end.min(long.len())].to_owned()
}

/// Days from 1970 to a date.
fn days(year: i64, month: i64, day: i64) -> i64 {
    // Years from March have the leap day at the end.
    let months = year * 12 + month - 3;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12));
    let leaps = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    year * 365 + leaps + (153 * month + 2) / 5 + day - 719_469
}

fn moment(year: &str, month: i64, day: &str, clock: &str) -> Option<i64> {
    let mut parts = clock.split(':').map(str::parse::<i64>);
    let mut part = || parts.next()?.ok();
    let (hour, minute, second) = (part()?, part()?, part()?);
    let year = year.parse().ok().filter(|y| (1970..3000).contains(y))?;
    let day = day.parse().ok().filter(|d| (1..=31).contains(d))?;
    Some(days(year, month, day) * 86_400 + hour % 24 * 3600 + minute % 60 * 60 + second % 61)
}

/// `2026-12-25T12:00:00Z`.
fn iso(text: &str) -> Option<i64> {
    let (date, clock) = text.strip_suffix('Z')?.split_once('T')?;
    let mut parts = date.split('-');
    let year = parts.next()?;
    let month = parts.next()?.parse().ok()?;
    moment(year, month, parts.next()?, clock)
}

/// `Fri, 25 Dec 2026 12:00:00 GMT`, as headers write it.
pub fn http_date(text: &str) -> Option<u64> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mut words = text.split_once(", ")?.1.split(' ');
    let day = words.next()?;
    let month = words.next()?;
    let month = MONTHS.iter().position(|known| *known == month)?;
    let year = words.next()?;
    let seconds = moment(year, month as i64 + 1, day, words.next()?)?;
    u64::try_from(seconds).ok()
}

/// The hours of an answer. `None` when it is not a forecast.
pub fn parse(body: &[u8]) -> Option<Vec<Hour>> {
    let value: Value = serde_json::from_slice(body).ok()?;
    let series = value.pointer("/properties/timeseries")?.as_array()?;
    let hour = |entry: &Value| {
        let data = entry.get("data")?;
        let symbol = ["next_1_hours", "next_6_hours", "next_12_hours"]
            .iter()
            .find_map(|span| data.get(span)?.pointer("/summary/symbol_code")?.as_str())
            .unwrap_or_default();
        let temperature = data.pointer("/instant/details/air_temperature")?.as_f64()?;
        Some(Hour {
            time: iso(entry.get("time")?.as_str()?)?,
            temperature: (temperature as f32).clamp(-100., 70.),
            symbol: symbol.chars().take(40).collect(),
        })
    };
    let hours: Vec<_> = series.iter().filter_map(hour).take(MOST).collect();
    (!hours.is_empty()).then_some(hours)
}

/// The hour that is going on, and the ones after it.
pub fn from(hours: &[Hour], now: i64) -> &[Hour] {
    let passed = hours.partition_point(|hour| hour.time <= now);
    &hours[passed.saturating_sub(1).min(hours.len())..]
}

#[derive(PartialEq, Debug)]
pub struct Day {
    /// Days since 1970, where the place is.
    pub day: i64,
    pub low: f32,
    pub high: f32,
    pub symbol: String,
}

/// The days after today. Each has the weather of the hour closest to noon.
pub fn coming_days(hours: &[Hour], offset: i64, now: i64, most: usize) -> Vec<Day> {
    let today = (now + offset).div_euclid(86_400);
    let mut found: Vec<(Day, i64)> = Vec::new();
    let mut count = 0;
    for hour in hours {
        let local = hour.time + offset;
        let day = local.div_euclid(86_400);
        if day <= today {
            continue;
        }
        let from_noon = (local.rem_euclid(86_400) - 43_200).abs();
        match found.last_mut() {
            Some((last, best)) if last.day == day => {
                last.low = last.low.min(hour.temperature);
                last.high = last.high.max(hour.temperature);
                if from_noon < *best {
                    *best = from_noon;
                    last.symbol.clone_from(&hour.symbol);
                }
            }
            _ if count == most => break,
            _ => {
                count += 1;
                let new = Day {
                    day,
                    low: hour.temperature,
                    high: hour.temperature,
                    symbol: hour.symbol.clone(),
                };
                found.push((new, from_noon));
            }
        }
    }
    found.into_iter().map(|(day, _)| day).collect()
}

/// `-3°`, in the unit that is wanted.
pub fn degrees(celsius: f32, fahrenheit: bool) -> String {
    let value = if fahrenheit {
        celsius * 9. / 5. + 32.
    } else {
        celsius
    };
    // Not `-0`.
    format!("{}°", value.round() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made up, in the shape of the service's answer.
    const ANSWER: &str = r#"{"type":"Feature","properties":{"meta":{},"timeseries":[
        {"time":"2026-12-25T11:00:00Z","data":{"instant":{"details":{"air_temperature":-0.4}},
            "next_1_hours":{"summary":{"symbol_code":"lightsnow"}}}},
        {"time":"2026-12-25T12:00:00Z","data":{"instant":{"details":{"air_temperature":1.5}},
            "next_6_hours":{"summary":{"symbol_code":"cloudy"}}}},
        {"time":"2026-12-26T00:00:00Z","data":{"instant":{"details":{"air_temperature":-7}},
            "next_6_hours":{"summary":{"symbol_code":"fog"}}}},
        {"time":"2026-12-26T12:00:00Z","data":{"instant":{"details":{"air_temperature":3}},
            "next_6_hours":{"summary":{"symbol_code":"rain"}}}},
        {"time":"2026-12-27T12:00:00Z","data":{"instant":{"details":{}}}}
    ]}}"#;

    #[test]
    fn an_answer_becomes_hours_and_days() {
        let hours = parse(ANSWER.as_bytes()).unwrap();
        assert_eq!(hours.len(), 4);
        let noon = 1_798_200_000;
        assert_eq!(hours[1].time, noon);
        assert_eq!(hours[1].symbol, "cloudy");
        assert_eq!(from(&hours, noon + 10)[0].time, noon);
        assert_eq!(from(&hours, 0).len(), 4);
        assert_eq!(from(&hours, noon * 2).len(), 1);
        let days = coming_days(&hours, 3600, noon, 3);
        assert_eq!(days.len(), 1);
        assert_eq!((days[0].low, days[0].high), (-7., 3.));
        assert_eq!(days[0].symbol, "rain");
        for broken in ["", "{}", "[1]", r#"{"properties":{"timeseries":[]}}"#] {
            assert_eq!(parse(broken.as_bytes()), None, "{broken}");
        }
    }

    #[test]
    fn dates_are_read() {
        assert_eq!(iso("1970-01-02T00:00:01Z"), Some(86_401));
        assert_eq!(
            http_date("Fri, 25 Dec 2026 12:00:00 GMT"),
            Some(1_798_200_000)
        );
        assert_eq!(http_date("soon"), None);
        assert_eq!(iso("2026-13-99T00:00:00Z"), None);
    }

    #[test]
    fn it_is_not_asked_more_often_than_allowed() {
        let now = 1_000_000;
        assert_eq!(next_ask(None, now), 0);
        let mut cached = Cached {
            asked: now,
            answered: now,
            expires: now + 100,
            ..Cached::default()
        };
        assert_eq!(next_ask(Some(&cached), now), now + USUAL);
        cached.expires = now + 2 * USUAL;
        assert_eq!(next_ask(Some(&cached), now), now + 2 * USUAL);
        cached.expires = now + 1000 * USUAL;
        assert_eq!(next_ask(Some(&cached), now), now + LONGEST_HOLD);
        // No answer: again, but not before half an hour.
        cached.asked = now + USUAL;
        assert_eq!(next_ask(Some(&cached), now + USUAL), now + USUAL + SOONEST);
        assert_eq!(next_ask(Some(&cached), 0), 0);
    }

    #[test]
    fn old_answers_are_told_apart() {
        let cached = Cached {
            asked: 100,
            answered: 100,
            ..Cached::default()
        };
        assert_eq!(age(&cached, 200), Age::Fresh);
        assert_eq!(age(&cached, 100 + OLD), Age::Old);
        assert_eq!(age(&cached, 100 + GONE), Age::Gone);
        let failed = Cached {
            asked: 3000,
            ..cached
        };
        assert_eq!(age(&failed, 3001), Age::Old);
    }

    #[test]
    fn coordinates_are_cut_to_two_decimals() {
        assert_eq!(cut(59.339_999), "59.33");
        assert_eq!(cut(-74.006_4), "-74.00");
        assert_eq!(cut(18.07), "18.07");
        assert_eq!(cut(5.), "5.00");
        assert_eq!(degrees(-0.4, false), "0°");
        assert_eq!(degrees(20., true), "68°");
    }
}
