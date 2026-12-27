//! A small reader of calendar files. It takes from each event what is needed
//! to say when it is. What it leaves out is listed in docs/linux.md.
use crate::civil::{self, DAY};

/// Lines that one file may have. More is not a calendar of a person.
const MOST_LINES: usize = 400_000;
const LONGEST_TITLE: usize = 200;

/// The clock that a time is written in.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Clock {
    /// Wherever the computer is.
    #[default]
    Here,
    Utc,
    Named(String),
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct When {
    /// What the clock says, in seconds since 1970.
    pub local: i64,
    pub clock: Clock,
    pub whole_day: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub uid: String,
    pub title: String,
    pub start: When,
    pub end: Option<When>,
    /// Seconds, where there is no end.
    pub length: Option<i64>,
    /// The rule as written.
    pub rule: Option<String>,
    pub more: Vec<When>,
    pub except: Vec<When>,
    /// Which time of a repeating event this one takes the place of.
    pub replaces: Option<When>,
    pub cancelled: bool,
}

/// Long lines are folded: a line that starts with a space goes on.
fn lines(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in text.lines().take(MOST_LINES) {
        match line.strip_prefix([' ', '\t']) {
            Some(rest) if !found.is_empty() => {
                if let Some(last) = found.last_mut() {
                    last.push_str(rest);
                }
            }
            _ => found.push(line.to_owned()),
        }
    }
    found
}

/// `NAME;KEY=VALUE:value`, where a quoted value can hold `:` and `;`.
fn split(line: &str) -> Option<(&str, &str, &str)> {
    let mut quoted = false;
    let colon = line.char_indices().find(|&(_, c)| {
        quoted ^= c == '"';
        c == ':' && !quoted
    })?;
    let (head, value) = (&line[..colon.0], &line[colon.0 + 1..]);
    let (name, about) = head.split_once(';').unwrap_or((head, ""));
    Some((name, about, value))
}

fn parameter<'a>(about: &'a str, wanted: &str) -> Option<&'a str> {
    let found = about.split(';').find_map(|part| {
        let (name, value) = part.split_once('=')?;
        name.eq_ignore_ascii_case(wanted).then_some(value)
    })?;
    Some(found.trim_matches('"'))
}

fn number(text: &str) -> Option<u32> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// `20271231`, `20271231T235900` or the same with `Z`.
pub fn time(value: &str, zone: Option<&str>) -> Option<When> {
    let part = |from: usize, to: usize| number(value.get(from..to)?);
    let (year, month, day) = (part(0, 4)?, part(4, 6)?, part(6, 8)?);
    if !(1..=12).contains(&month) || day == 0 || day > civil::month_length(year as i32, month) {
        return None;
    }
    let date = civil::days(year as i32, month, day) * DAY;
    let rest = &value[8..];
    if rest.is_empty() {
        return Some(When {
            local: date,
            clock: Clock::Here,
            whole_day: true,
        });
    }
    let (hour, minute, second) = (part(9, 11)?, part(11, 13)?, part(13, 15)?);
    if value.get(8..9) != Some("T") || hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let clock = match (value.get(15..), zone) {
        (Some("Z"), _) => Clock::Utc,
        (Some(""), Some(zone)) => Clock::Named(zone.to_owned()),
        (Some(""), None) => Clock::Here,
        _ => return None,
    };
    Some(When {
        local: date + i64::from(hour * 3600 + minute * 60 + second),
        clock,
        whole_day: false,
    })
}

/// `P1DT2H30M` in seconds.
pub fn duration(value: &str) -> Option<i64> {
    let rest = value.strip_prefix('+').unwrap_or(value).strip_prefix('P')?;
    let mut total = 0i64;
    let mut digits = String::new();
    for c in rest.chars() {
        let unit = match c {
            'W' => 7 * DAY,
            'D' => DAY,
            'H' => 3600,
            'M' => 60,
            'S' => 1,
            'T' => continue,
            c if c.is_ascii_digit() && digits.len() < 7 => {
                digits.push(c);
                continue;
            }
            _ => return None,
        };
        total += std::mem::take(&mut digits).parse::<i64>().ok()? * unit;
    }
    digits.is_empty().then_some(total)
}

fn words(value: &str) -> String {
    let mut text = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        let c = match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => ' ',
                Some(next) => next,
                None => break,
            },
            c => c,
        };
        text.push(c);
    }
    text.trim().chars().take(LONGEST_TITLE).collect()
}

/// The events of a calendar, or of one event alone.
pub fn read(text: &str) -> Vec<Item> {
    let mut items = Vec::new();
    let mut item: Option<(Item, bool)> = None;
    // An alarm inside an event has lines with the same names.
    let mut inside = 0;
    for line in lines(text) {
        let Some((name, about, value)) = split(&line) else {
            continue;
        };
        let name = name.to_ascii_uppercase();
        match (name.as_str(), &mut item) {
            ("BEGIN", None) if value.eq_ignore_ascii_case("VEVENT") => {
                item = Some((Item::default(), false));
            }
            ("BEGIN", Some(_)) => inside += 1,
            ("END", Some(_)) if inside > 0 => inside -= 1,
            ("END", Some(_)) => {
                if let Some((done, true)) = item.take() {
                    items.push(done);
                }
            }
            (_, Some((item, started))) if inside == 0 => {
                property(item, started, &name, about, value);
            }
            _ => {}
        }
    }
    items
}

fn property(item: &mut Item, started: &mut bool, name: &str, about: &str, value: &str) {
    let zone = parameter(about, "TZID");
    let many = |into: &mut Vec<When>| {
        into.extend(value.split(',').filter_map(|value| time(value, zone)));
    };
    match name {
        "UID" => item.uid = value.to_owned(),
        "SUMMARY" => item.title = words(value),
        "DTSTART" => {
            if let Some(start) = time(value, zone) {
                (item.start, *started) = (start, true);
            }
        }
        "DTEND" => item.end = time(value, zone),
        "DURATION" => item.length = duration(value),
        "RRULE" => item.rule = Some(value.to_owned()),
        "EXDATE" => many(&mut item.except),
        "RDATE" => many(&mut item.more),
        "RECURRENCE-ID" => item.replaces = time(value, zone),
        "STATUS" => item.cancelled = value.eq_ignore_ascii_case("CANCELLED"),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folded_lines_quoted_zones_and_alarms_inside_events() {
        let text = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\n\
            SUMMARY:Lunch\\, with a long\r\n  name\r\n\
            DTSTART;TZID=\"Europe/Stockholm\":20270105T120000\r\nDURATION:PT1H30M\r\n\
            BEGIN:VALARM\r\nSUMMARY:not this\r\nDURATION:PT5M\r\nEND:VALARM\r\n\
            EXDATE:20270112T120000Z,20270119T120000Z\r\nEND:VEVENT\r\n\
            BEGIN:VEVENT\r\nSUMMARY:no start\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let items = read(text);
        assert_eq!(items.len(), 1);
        let item = &items[0];
        assert_eq!(item.title, "Lunch, with a long name");
        assert_eq!(item.start.clock, Clock::Named("Europe/Stockholm".into()));
        assert_eq!(item.length, Some(5400));
        assert_eq!(item.except.len(), 2);
        assert_eq!(item.except[0].clock, Clock::Utc);
    }

    #[test]
    fn times_that_are_no_times_are_left_out() {
        for text in [
            "",
            "2027",
            "20271332",
            "20270230",
            "20270101T25",
            "20270101X120000",
            "20270101T120000+01",
            "éééééééé",
        ] {
            assert!(time(text, None).is_none(), "{text}");
        }
        assert!(time("20270101", None).unwrap().whole_day);
        assert_eq!(duration("P1W"), Some(7 * DAY));
        assert_eq!(duration("P1DT1S"), Some(DAY + 1));
        assert_eq!(duration("-PT5M"), None);
        assert_eq!(duration("PT5"), None);
        for text in [
            "",
            ":",
            "BEGIN:VEVENT",
            "BEGIN:VEVENT\nDTSTART:\nEND:VEVENT",
        ] {
            assert!(read(text).is_empty(), "{text}");
        }
    }
}
