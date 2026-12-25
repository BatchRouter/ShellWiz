//! The weeks of the calendar by the rules of the region.
#[cfg(target_os = "linux")]
use std::sync::Mutex;
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

/// Monday is 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rules {
    pub first_day: u8,
    /// How many days of the new year the first week needs.
    pub min_days: u8,
}

/// ISO 8601, used until the region has been read.
impl Default for Rules {
    fn default() -> Self {
        Self {
            first_day: 0,
            min_days: 4,
        }
    }
}

/// Days from 1 January of year 1, which was a Monday.
pub fn day_number(year: i32, month: u16, day: u16) -> i64 {
    let mut days = january(year) + i64::from(day) - 1;
    for earlier in 1..month {
        let month = super::calendar::Month {
            year,
            month: earlier,
        };
        days += i64::from(month.days());
    }
    days
}

fn january(year: i32) -> i64 {
    let years = i64::from(year) - 1;
    365 * years + years / 4 - years / 100 + years / 400
}

/// The number of the week that holds this day.
pub fn number(day: i64, rules: Rules) -> i64 {
    let weekday = day.rem_euclid(7);
    let start = day - (weekday - i64::from(rules.first_day)).rem_euclid(7);
    // The week belongs to the year that holds this day of it.
    let decides = start + 7 - i64::from(rules.min_days);
    let mut year = i32::try_from(decides / 366 + 1).unwrap_or(1);
    while january(year + 1) <= decides {
        year += 1;
    }
    (decides - january(year)) / 7 + 1
}

/// What `locale -k LC_TIME` says.
#[cfg(any(test, target_os = "linux"))]
pub fn parse(text: &str) -> Rules {
    let number = |key: &str| {
        let line = text.lines().find_map(|line| line.strip_prefix(key))?;
        line.strip_prefix('=')?.trim().parse::<u32>().ok()
    };
    let mut rules = Rules::default();
    // The first day counts from a date that the region names.
    if let (Some(date), Some(first @ 1..=7)) = (number("week-1stday"), number("first_weekday")) {
        let (year, month, day) = (date / 10_000, date / 100 % 100, date % 100);
        if (1..=12).contains(&month) && (1..=31).contains(&day) && year > 0 {
            let base = day_number(year as i32, month as u16, day as u16);
            rules.first_day = (base + i64::from(first) - 1).rem_euclid(7) as u8;
        }
    }
    if let Some(days @ 1..=7) = number("week-1stweek") {
        rules.min_days = days as u8;
    }
    rules
}

/// The day chosen under Date & time, where 0 is Sunday and 7 leaves it to
/// the region.
#[cfg(any(test, target_os = "linux"))]
pub fn chosen(rules: Rules, answer: &str) -> Rules {
    match answer.trim().parse::<u8>() {
        Ok(day @ 0..=6) => Rules {
            first_day: (day + 6) % 7,
            ..rules
        },
        _ => rules,
    }
}

#[cfg(target_os = "linux")]
fn read() -> Option<Rules> {
    let wait = Duration::from_secs(3);
    // Our own helper asks every tool in plain English, which would answer with
    // the rules of no region at all.
    let answer = std::process::Command::new("locale")
        .args(["-k", "LC_TIME"])
        .output()
        .ok()?;
    let rules = parse(&String::from_utf8_lossy(&answer.stdout));
    let key = ["get", "org.cinnamon.desktop.interface", "first-day-of-week"];
    let own = crate::control::run("gsettings", &key, wait);
    Some(own.map_or(rules, |own| chosen(rules, &own)))
}

/// The rules of this computer's region. Read beside the screen, and again when
/// they are asked for after a while.
#[cfg(target_os = "linux")]
pub fn rules(ctx: &eframe::egui::Context) -> Rules {
    static KNOWN: Mutex<(Option<Rules>, Option<Instant>)> = Mutex::new((None, None));
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    let stale = known
        .1
        .is_none_or(|asked| asked.elapsed() > Duration::from_secs(5));
    if stale && !cfg!(test) {
        known.1 = Some(Instant::now());
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let found = read();
            let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
            if found.is_some() && known.0 != found {
                known.0 = found;
                ctx.request_repaint();
            }
        });
    }
    known.0.unwrap_or_default()
}

/// Elsewhere the region is not asked yet.
#[cfg(not(target_os = "linux"))]
pub fn rules(_: &eframe::egui::Context) -> Rules {
    Rules::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const US: Rules = Rules {
        first_day: 6,
        min_days: 1,
    };

    #[test]
    fn the_region_says_where_a_week_begins() {
        let swedish = "week-ndays=7\nweek-1stday=19971130\nweek-1stweek=4\nfirst_weekday=2\n";
        assert_eq!(parse(swedish), Rules::default());
        let american = "week-1stday=19971130\nweek-1stweek=1\nfirst_weekday=1\n";
        assert_eq!(parse(american), US);
        assert_eq!(parse("week-1stday=x\nfirst_weekday=9\n"), Rules::default());
        assert_eq!(chosen(US, "7\n"), US);
        assert_eq!(chosen(US, "1\n").first_day, 0);
        assert_eq!(chosen(Rules::default(), "0").first_day, 6);
        assert_eq!(chosen(Rules::default(), "6").first_day, 5);
    }

    #[test]
    fn weeks_are_counted_by_the_rules() {
        let iso = Rules::default();
        let of = |year, month, day, rules| number(day_number(year, month, day), rules);
        assert_eq!(of(2026, 1, 1, iso), 1);
        assert_eq!(of(2026, 12, 31, iso), 53);
        // Friday 1 January 2027 still belongs to the old year.
        assert_eq!(of(2027, 1, 1, iso), 53);
        assert_eq!(of(2027, 1, 4, iso), 1);
        assert_eq!(of(2024, 12, 30, iso), 1);
        assert_eq!(of(2027, 1, 1, US), 1);
        assert_eq!(of(2027, 1, 3, US), 2);
        assert_eq!(of(2026, 12, 27, US), 1);
    }
}
