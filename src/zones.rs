//! What time it is somewhere else, for the search field.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(not(windows))]
#[path = "zones/files.rs"]
mod system;
#[cfg(windows)]
#[path = "zones/windows.rs"]
mod system;

const DAY: i64 = 86_400;
const LONGEST: usize = 80;

/// Places that the list of time zones does not name.
const PLACES: &[(&str, &str)] = &[
    ("UTC", "Etc/UTC"),
    ("GMT", "Etc/UTC"),
    ("CET", "Europe/Paris"),
    ("PST", "America/Los_Angeles"),
    ("EST", "America/New_York"),
    ("Abu Dhabi", "Asia/Dubai"),
    ("Atlanta", "America/New_York"),
    ("Austin", "America/Chicago"),
    ("Bangalore", "Asia/Kolkata"),
    ("Barcelona", "Europe/Madrid"),
    ("Beijing", "Asia/Shanghai"),
    ("Boston", "America/New_York"),
    ("Cape Town", "Africa/Johannesburg"),
    ("Dallas", "America/Chicago"),
    ("Delhi", "Asia/Kolkata"),
    ("Edinburgh", "Europe/London"),
    ("Frankfurt", "Europe/Berlin"),
    ("Geneva", "Europe/Zurich"),
    ("Gothenburg", "Europe/Stockholm"),
    ("Hamburg", "Europe/Berlin"),
    ("Hanoi", "Asia/Bangkok"),
    ("Houston", "America/Chicago"),
    ("Kyoto", "Asia/Tokyo"),
    ("Las Vegas", "America/Los_Angeles"),
    ("Miami", "America/New_York"),
    ("Milan", "Europe/Rome"),
    ("Montreal", "America/Toronto"),
    ("Mumbai", "Asia/Kolkata"),
    ("Munich", "Europe/Berlin"),
    ("New Delhi", "Asia/Kolkata"),
    ("Osaka", "Asia/Tokyo"),
    ("Philadelphia", "America/New_York"),
    ("Rio de Janeiro", "America/Sao_Paulo"),
    ("San Diego", "America/Los_Angeles"),
    ("San Francisco", "America/Los_Angeles"),
    ("Seattle", "America/Los_Angeles"),
    ("Shenzhen", "Asia/Shanghai"),
    ("St Petersburg", "Europe/Moscow"),
    ("Tel Aviv", "Asia/Jerusalem"),
    ("Washington", "America/New_York"),
    ("Wellington", "Pacific/Auckland"),
    // Countries with one time.
    ("Austria", "Europe/Vienna"),
    ("Belgium", "Europe/Brussels"),
    ("China", "Asia/Shanghai"),
    ("Denmark", "Europe/Copenhagen"),
    ("Egypt", "Africa/Cairo"),
    ("England", "Europe/London"),
    ("Finland", "Europe/Helsinki"),
    ("France", "Europe/Paris"),
    ("Germany", "Europe/Berlin"),
    ("Greece", "Europe/Athens"),
    ("Iceland", "Atlantic/Reykjavik"),
    ("India", "Asia/Kolkata"),
    ("Ireland", "Europe/Dublin"),
    ("Israel", "Asia/Jerusalem"),
    ("Italy", "Europe/Rome"),
    ("Japan", "Asia/Tokyo"),
    ("Netherlands", "Europe/Amsterdam"),
    ("Norway", "Europe/Oslo"),
    ("Pakistan", "Asia/Karachi"),
    ("Philippines", "Asia/Manila"),
    ("Poland", "Europe/Warsaw"),
    ("South Africa", "Africa/Johannesburg"),
    ("South Korea", "Asia/Seoul"),
    ("Sweden", "Europe/Stockholm"),
    ("Switzerland", "Europe/Zurich"),
    ("Taiwan", "Asia/Taipei"),
    ("Thailand", "Asia/Bangkok"),
    ("Turkey", "Europe/Istanbul"),
    ("UK", "Europe/London"),
    ("Vietnam", "Asia/Bangkok"),
];

/// Words around the place in a question such as "what time is it in Tokyo".
const FILLERS: &[&str] = &[
    "what", "what's", "whats", "is", "it", "the", "time", "now", "current", "right", "in", "at",
];

#[derive(Clone, Debug, PartialEq)]
enum Place {
    Here,
    There { name: String, zone: String },
}

/// When and where a question is asked.
struct Clock {
    now: i64,
    twelve_hours: bool,
    /// The zone of this computer, or `None` for the one it is set to.
    here: Option<&'static str>,
}

/// The answers to "time in Tokyo", "9:00 in Tokyo" or "3 pm Paris to Tokyo".
/// "9:00 in Tokyo" can be meant both ways, so it has two.
pub fn answers(text: &str, twelve_hours: bool) -> Vec<String> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let clock = Clock {
        now: now.map_or(0, |time| time.as_secs() as i64),
        twelve_hours,
        here: None,
    };
    clock.answers(text).unwrap_or_default()
}

impl Clock {
    fn answers(&self, text: &str) -> Option<Vec<String>> {
        let text = text.trim().trim_end_matches('?').to_lowercase();
        if text.chars().count() > LONGEST {
            return None;
        }
        let Some((time, rest)) = time_of_day(&text) else {
            return Some(vec![self.time_now(&asked_place(&text)?)?]);
        };
        let ways = ways(rest)?;
        ways.iter()
            .map(|(from, to)| self.other_time(time, from, to))
            .collect()
    }

    fn offset(&self, place: &Place, utc: i64) -> Option<i64> {
        match place {
            Place::Here => system::offset(self.here, utc),
            Place::There { zone, .. } => system::offset(Some(zone), utc),
        }
    }

    fn time_now(&self, place: &Place) -> Option<String> {
        let here = self.now + self.offset(&Place::Here, self.now)?;
        let there = self.now + self.offset(place, self.now)?;
        let day = match there.div_euclid(DAY) - here.div_euclid(DAY) {
            0 => "",
            1 => ", tomorrow",
            _ => ", yesterday",
        };
        Some(format!("{} {}{day}", self.show(there), place.name()))
    }

    /// `time` counts from midnight today, where it is asked for.
    fn other_time(&self, time: i64, from: &Place, to: &Place) -> Option<String> {
        let today = (self.now + self.offset(from, self.now)?).div_euclid(DAY);
        let start = today * DAY + time;
        // Twice, because the offset can change between now and then.
        let near = start - self.offset(from, self.now)?;
        let utc = start - self.offset(from, near)?;
        let end = utc + self.offset(to, utc)?;
        let day = match end.div_euclid(DAY) - today {
            0 => "",
            1 => ", the next day",
            _ => ", the day before",
        };
        Some(format!(
            "{} {} is {} {}{day}",
            self.show(start),
            from.name(),
            self.show(end),
            to.name(),
        ))
    }

    fn show(&self, time: i64) -> String {
        let minutes = time.rem_euclid(DAY) / 60;
        let text = format!("{:02}:{:02}", minutes / 60, minutes % 60);
        if self.twelve_hours {
            return crate::clock::twelve_hour(&text);
        }
        text
    }
}

impl Place {
    fn name(&self) -> String {
        match self {
            Self::Here => "here".into(),
            Self::There { name, .. } => format!("in {name}"),
        }
    }
}

/// The place in a question for the time now.
fn asked_place(text: &str) -> Option<Place> {
    let words = || text.split_whitespace();
    if !words().any(|word| word == "time") {
        return None;
    }
    let place: Vec<_> = words().filter(|word| !FILLERS.contains(word)).collect();
    place_named(&place.join(" ")).filter(|place| *place != Place::Here)
}

/// From where to where: "tokyo", "in tokyo", "to tokyo", "paris to tokyo".
fn ways(text: &str) -> Option<Vec<(Place, Place)>> {
    let text = format!(" {} ", text.trim());
    let (from, to) = if let Some(places) = text.split_once(" to ") {
        places
    } else {
        match text.rsplit_once(" in ") {
            Some(("", place)) => {
                let place = place_named(place)?;
                return Some(vec![(place.clone(), Place::Here), (Place::Here, place)]);
            }
            Some(places) => places,
            None => (text.as_str(), "here"),
        }
    };
    let from = match from.trim() {
        "" => Place::Here,
        from => place_named(from)?,
    };
    let to = place_named(to)?;
    (from != to).then(|| vec![(from, to)])
}

fn place_named(text: &str) -> Option<Place> {
    let text = text.trim();
    let text = text.strip_prefix("in ").unwrap_or(text);
    let text = text.strip_suffix(" time").unwrap_or(text);
    if matches!(text, "here" | "my" | "local") {
        return Some(Place::Here);
    }
    let there = |name: &str, zone: &str| Place::There {
        name: name.into(),
        zone: zone.into(),
    };
    let known = PLACES
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(text));
    if let Some((name, zone)) = known {
        return Some(there(name, zone));
    }
    zones().iter().find_map(|zone| {
        let city = city(zone)?;
        city.eq_ignore_ascii_case(text).then(|| there(&city, zone))
    })
}

fn zones() -> &'static [String] {
    static ZONES: OnceLock<Vec<String>> = OnceLock::new();
    ZONES.get_or_init(system::names)
}

/// `America/Argentina/Buenos_Aires` as `Buenos Aires`.
fn city(zone: &str) -> Option<String> {
    let city = zone.split_once('/')?.1.rsplit('/').next()?;
    Some(city.replace('_', " "))
}

/// Every name that a time can be asked for, with the name of its zone. It reads
/// files, so not while drawing.
pub fn places() -> Vec<(String, String)> {
    let listed = zones()
        .iter()
        .filter(|zone| !zone.starts_with("Etc/"))
        .filter_map(|zone| Some((city(zone)?, zone.clone())));
    let named = PLACES
        .iter()
        .map(|(name, zone)| ((*name).to_owned(), (*zone).to_owned()));
    let mut places: Vec<_> = named.chain(listed).collect();
    places.sort();
    places.dedup_by(|one, other| one.0 == other.0);
    places
}

/// Seconds to add to UTC at that moment, or for `None` where this computer is.
pub fn offset_of(zone: Option<&str>, utc: i64) -> Option<i64> {
    system::offset(zone, utc)
}

/// Seconds to add to UTC in a zone at that moment. It reads files.
pub fn offset(zone: &str, utc: i64) -> Option<i64> {
    system::offset(Some(zone), utc)
}

/// A time at the start of the text, in seconds, and what follows it. A number
/// alone is not a time.
fn time_of_day(text: &str) -> Option<(i64, &str)> {
    for (word, hour) in [("noon", 12), ("midnight", 0)] {
        if let Some(rest) = after_word(text, word) {
            return Some((hour * 3600, rest));
        }
    }
    let (hour, rest) = number(text)?;
    let (minute, rest) = match rest.strip_prefix(':') {
        Some(rest) => {
            let (minute, after) = number(rest)?;
            if rest.len() - after.len() != 2 {
                return None;
            }
            (Some(minute), after)
        }
        None => (None, rest),
    };
    let half = ["am", "pm"]
        .iter()
        .find_map(|half| Some((*half, after_word(rest.trim_start(), half)?)));
    let (hour, rest) = match half {
        Some((half, rest)) if (1..=12).contains(&hour) => {
            (hour % 12 + if half == "pm" { 12 } else { 0 }, rest)
        }
        None if minute.is_some() && hour < 24 => (hour, rest),
        _ => return None,
    };
    let minute = minute.unwrap_or(0);
    (minute < 60).then_some((hour * 3600 + minute * 60, rest))
}

fn number(text: &str) -> Option<(i64, &str)> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (digits, rest) = text.split_at(end);
    (digits.len() <= 2)
        .then(|| digits.parse().ok())?
        .map(|number| (number, rest))
}

fn after_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = text.strip_prefix(word)?;
    (!rest.starts_with(char::is_alphanumeric)).then_some(rest)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 24 December 2026, 13:00 in Stockholm.
    const WINTER: i64 = 1_798_113_600;
    /// 1 July 2026, 14:00 in Stockholm.
    const SUMMER: i64 = 1_782_907_200;

    fn ask(now: i64, text: &str) -> Vec<String> {
        let clock = Clock {
            now,
            twelve_hours: false,
            here: Some("Europe/Stockholm"),
        };
        clock.answers(text).unwrap_or_default()
    }

    #[test]
    fn it_knows_the_time_elsewhere() {
        assert_eq!(ask(WINTER, "time in Tokyo"), ["21:00 in Tokyo"]);
        assert_eq!(ask(WINTER, "Tokyo time"), ["21:00 in Tokyo"]);
        assert_eq!(
            ask(WINTER, "What time is it in San Francisco?"),
            ["04:00 in San Francisco"]
        );
        assert_eq!(ask(WINTER, "time buenos aires"), ["09:00 in Buenos Aires"]);
        assert_eq!(
            ask(WINTER, "time in auckland"),
            ["01:00 in Auckland, tomorrow"]
        );
        assert_eq!(ask(SUMMER, "time in new york"), ["08:00 in New York"]);
        assert_eq!(ask(SUMMER, "time in india"), ["17:30 in India"]);
    }

    #[test]
    fn a_time_can_be_meant_both_ways() {
        assert_eq!(
            ask(WINTER, "9:00 in Tokyo"),
            [
                "09:00 in Tokyo is 01:00 here",
                "09:00 here is 17:00 in Tokyo"
            ]
        );
    }

    #[test]
    fn a_time_is_moved_from_one_place_to_another() {
        assert_eq!(
            ask(WINTER, "20:15 to tokyo"),
            ["20:15 here is 04:15 in Tokyo, the next day"]
        );
        assert_eq!(
            ask(WINTER, "3 pm new york to paris"),
            ["15:00 in New York is 21:00 in Paris"]
        );
        assert_eq!(
            ask(WINTER, "3:30pm london time in tokyo"),
            ["15:30 in London is 00:30 in Tokyo, the next day"]
        );
        assert_eq!(ask(WINTER, "noon utc"), ["12:00 in UTC is 13:00 here"]);
        assert_eq!(
            ask(WINTER, "0:30 here to london"),
            ["00:30 here is 23:30 in London, the day before"]
        );
    }

    #[test]
    fn hours_follow_the_clock_on_the_taskbar() {
        let clock = Clock {
            now: WINTER,
            twelve_hours: true,
            here: Some("Europe/Stockholm"),
        };
        assert_eq!(
            clock.answers("time in tokyo").unwrap(),
            ["9:00 PM in Tokyo"]
        );
    }

    #[test]
    fn every_place_has_a_time() {
        for (name, zone) in PLACES {
            assert!(system::offset(Some(zone), WINTER).is_some(), "{name}");
        }
        assert!(system::offset(None, WINTER).is_some());
    }

    #[test]
    fn ordinary_searches_have_no_answer() {
        for text in [
            "",
            "time",
            "time here",
            "tokyo",
            "timer",
            "time machine",
            "9 in tokyo",
            "9:0 in tokyo",
            "9:000 in tokyo",
            "25:00 in tokyo",
            "9:75 in tokyo",
            "13 pm tokyo",
            "0 am tokyo",
            "9:00",
            "9:00 in",
            "9:00 to",
            "9:00 in nowhere",
            "9:00 tokyo to tokyo",
            "9:00 here to here",
            "5 pm",
            "10 pmx tokyo",
            "å:00 in tokyo",
        ] {
            assert_eq!(ask(WINTER, text), Vec::<String>::new(), "{text}");
        }
    }
}
