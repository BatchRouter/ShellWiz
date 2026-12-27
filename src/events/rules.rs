//! Which times of the events fall on the days that are shown.
use super::{
    Event,
    ics::{Clock, Item, When},
};
use crate::civil::{self, DAY};

/// How many days, weeks, months or years of one rule are gone through.
const MOST_PERIODS: i64 = 60_000;

/// The offset of a zone by name, or of this computer's.
pub type Zones<'a> = &'a dyn Fn(Option<&str>, i64) -> Option<i64>;

/// Calendars write a zone as `/some.where/Tzfile/Europe/Paris` too. An unknown
/// one counts as this computer's.
fn zone_name<'a>(name: &'a str, zones: Zones) -> Option<&'a str> {
    let mut rest = name;
    loop {
        if zones(Some(rest), 0).is_some() {
            return Some(rest);
        }
        rest = rest.split_once('/')?.1;
    }
}

fn moment(when: &When, local: i64, zones: Zones) -> i64 {
    let zone = match &when.clock {
        Clock::Utc => return local,
        Clock::Here => None,
        Clock::Named(name) => zone_name(name, zones),
    };
    civil::moment(local, |utc| zones(zone, utc).unwrap_or(0))
}

#[derive(Default)]
struct Rule {
    freq: String,
    interval: i64,
    count: Option<u32>,
    until: Option<When>,
    /// Which one in the month, or 0 for all, and the weekday.
    weekdays: Vec<(i64, u32)>,
    month_days: Vec<i64>,
    months: Vec<u32>,
    week_start: u32,
}

fn weekday(text: &str) -> Option<u32> {
    let names = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    let at = names.iter().position(|name| *name == text)?;
    Some(at as u32)
}

/// `None` for a rule with parts that are not known. Its event shows once.
fn rule(text: &str) -> Option<Rule> {
    let mut rule = Rule {
        interval: 1,
        ..Rule::default()
    };
    for part in text.split(';').filter(|part| !part.is_empty()) {
        let (name, value) = part.split_once('=')?;
        let numbers = || value.split(',').map(|one| one.parse::<i64>().ok());
        match name {
            "FREQ" => rule.freq = value.to_owned(),
            "INTERVAL" => rule.interval = value.parse().ok().filter(|n| (1..=1000).contains(n))?,
            "COUNT" => rule.count = Some(value.parse().ok()?),
            "UNTIL" => rule.until = Some(super::ics::time(value, None)?),
            "WKST" => rule.week_start = weekday(value)?,
            "BYDAY" => {
                for one in value.split(',') {
                    let (which, day) = one.split_at_checked(one.len().checked_sub(2)?)?;
                    let which = if which.is_empty() {
                        0
                    } else {
                        which.parse().ok()?
                    };
                    rule.weekdays.push((which, weekday(day)?));
                }
            }
            "BYMONTHDAY" => rule.month_days = numbers().collect::<Option<_>>()?,
            "BYMONTH" => {
                rule.months = numbers()
                    .map(|n| n.filter(|n| (1..=12).contains(n)).map(|n| n as u32))
                    .collect::<Option<_>>()?;
            }
            _ => return None,
        }
    }
    let known = ["DAILY", "WEEKLY", "MONTHLY", "YEARLY"].contains(&rule.freq.as_str());
    // "The second Monday of the year" is not read.
    let of_year = rule.freq == "YEARLY" && rule.months.is_empty() && !rule.weekdays.is_empty();
    (known && !of_year).then_some(rule)
}

/// The days of one month that the rule picks.
fn in_month(rule: &Rule, year: i32, month: u32, start_day: u32) -> Vec<i64> {
    let length = i64::from(civil::month_length(year, month));
    let first = civil::days(year, month, 1);
    let numbered = rule
        .month_days
        .iter()
        .map(|&day| if day < 0 { length + day + 1 } else { day });
    let mut days: Vec<i64> = numbered.filter(|day| (1..=length).contains(day)).collect();
    if !rule.weekdays.is_empty() {
        let fits = |day: i64| {
            let weekday = civil::weekday(first + day - 1);
            let (from_start, from_end) = ((day - 1) / 7 + 1, -((length - day) / 7 + 1));
            rule.weekdays.iter().any(|&(which, wanted)| {
                wanted == weekday && (which == 0 || which == from_start || which == from_end)
            })
        };
        if rule.month_days.is_empty() {
            days = (1..=length).collect();
        }
        days.retain(|&day| fits(day));
    } else if rule.month_days.is_empty() && i64::from(start_day) <= length {
        days.push(i64::from(start_day));
    }
    days.sort_unstable();
    days.dedup();
    days.into_iter().map(|day| first + day - 1).collect()
}

/// The days that the rule picks in its `number`th turn, in order.
fn period(rule: &Rule, first: i64, number: i64) -> (i64, Vec<i64>) {
    let (year, month, day) = civil::date(first);
    let step = number.saturating_mul(rule.interval);
    let wanted_month = |month: u32| rule.months.is_empty() || rule.months.contains(&month);
    match rule.freq.as_str() {
        "DAILY" => {
            let at = first + step;
            let (year, month, of_month) = civil::date(at);
            let length = i64::from(civil::month_length(year, month));
            let weekday = civil::weekday(at);
            let fits = wanted_month(month)
                && (rule.weekdays.is_empty()
                    || rule.weekdays.iter().any(|&(_, wanted)| wanted == weekday))
                && (rule.month_days.is_empty()
                    || rule.month_days.iter().any(|&wanted| {
                        wanted == i64::from(of_month) || wanted == i64::from(of_month) - length - 1
                    }));
            (at, fits.then_some(at).into_iter().collect())
        }
        "WEEKLY" => {
            let start = i64::from(rule.week_start);
            let week = first - (i64::from(civil::weekday(first)) - start).rem_euclid(7) + step * 7;
            let own = civil::weekday(first);
            let days = (week..week + 7).filter(|&at| {
                let weekday = civil::weekday(at);
                let fits = if rule.weekdays.is_empty() {
                    weekday == own
                } else {
                    rule.weekdays.iter().any(|&(_, wanted)| wanted == weekday)
                };
                fits && wanted_month(civil::date(at).1)
            });
            (week, days.collect())
        }
        "MONTHLY" => {
            let months = i64::from(year) * 12 + i64::from(month) - 1 + step;
            let (year, month) = (
                months.div_euclid(12) as i32,
                months.rem_euclid(12) as u32 + 1,
            );
            let days = if wanted_month(month) {
                in_month(rule, year, month, day)
            } else {
                Vec::new()
            };
            (civil::days(year, month, 1), days)
        }
        _ => {
            let year = year.saturating_add(step.min(10_000) as i32);
            let mut months = if rule.months.is_empty() {
                vec![month]
            } else {
                rule.months.clone()
            };
            months.sort_unstable();
            let days = months
                .iter()
                .flat_map(|&month| in_month(rule, year, month, day));
            (civil::days(year, 1, 1), days.collect())
        }
    }
}

/// The start of every time of the item that can reach the days up to `to`.
fn starts(item: &Item, to: i64, zones: Zones) -> Vec<i64> {
    let start = item.start.local;
    let mut found = vec![start];
    if let Some(rule) = item.rule.as_deref().and_then(rule) {
        let first = start.div_euclid(DAY);
        let time = start.rem_euclid(DAY);
        let until = rule.until.as_ref().map(|until| {
            if until.whole_day || item.start.whole_day {
                // The whole of the last day.
                let last = until.local.div_euclid(DAY) * DAY + DAY - 1;
                moment(&item.start, last, zones)
            } else if until.clock == Clock::Utc {
                until.local
            } else {
                moment(&item.start, until.local, zones)
            }
        });
        // The start is the first time, and counts.
        let mut counted = 1;
        'periods: for number in 0..MOST_PERIODS {
            let (reached, days) = period(&rule, first, number);
            if reached > to + 1 {
                break;
            }
            for day in days {
                let local = day * DAY + time;
                if local <= start {
                    continue;
                }
                let over = rule.count.is_some_and(|count| counted >= count)
                    || until.is_some_and(|until| moment(&item.start, local, zones) > until);
                if over || day > to + 1 {
                    break 'periods;
                }
                counted += 1;
                found.push(local);
            }
        }
    }
    found
}

/// What the clock here says at a time of the item.
fn here(when: &When, local: i64, zones: Zones) -> i64 {
    if when.whole_day || when.clock == Clock::Here {
        return local;
    }
    let utc = moment(when, local, zones);
    utc + zones(None, utc).unwrap_or(0)
}

/// The events from the day `from` up to, not with, the day `to`.
pub fn expand(
    items: Vec<Item>,
    from: i64,
    to: i64,
    color: Option<[u8; 3]>,
    zones: Zones,
) -> Vec<Event> {
    // The times that another item speaks for.
    let replaced: std::collections::HashSet<(&str, i64)> = items
        .iter()
        .filter_map(|item| {
            let when = item.replaces.as_ref()?;
            Some((item.uid.as_str(), moment(when, when.local, zones)))
        })
        .collect();
    let mut events = Vec::new();
    for item in items.iter().filter(|item| !item.cancelled) {
        let whole = item.start.whole_day;
        let length = match (&item.end, item.length) {
            // Days, not hours: one is 25 hours long when the clock goes back.
            (Some(end), _) if whole => end.local - item.start.local,
            (Some(end), _) => {
                moment(end, end.local, zones) - moment(&item.start, item.start.local, zones)
            }
            (None, Some(length)) => length,
            (None, None) if whole => DAY,
            (None, None) => 0,
        }
        .clamp(0, 366 * DAY);
        let except: Vec<i64> = item
            .except
            .iter()
            .map(|when| moment(when, when.local, zones))
            .collect();
        let mut times: Vec<(When, bool)> = if item.replaces.is_some() {
            vec![(item.start.clone(), false)]
        } else {
            let at = |local| When {
                local,
                ..item.start.clone()
            };
            let ruled = starts(item, to, zones).into_iter();
            let listed = item.more.iter().cloned();
            ruled
                .map(at)
                .chain(listed)
                .map(|when| (when, true))
                .collect()
        };
        times.sort_by_key(|(when, _)| when.local);
        times.dedup_by_key(|(when, _)| when.local);
        for (when, of_rule) in times {
            let utc = moment(&when, when.local, zones);
            let gone = except.contains(&utc) || replaced.contains(&(item.uid.as_str(), utc));
            if of_rule && gone {
                continue;
            }
            let start = here(&when, when.local, zones);
            let end = if whole {
                start + length
            } else {
                let ends = utc + length;
                ends + zones(None, ends).unwrap_or(0)
            };
            let event = Event {
                start,
                end,
                all_day: whole,
                title: item.title.clone(),
                color,
            };
            if start < to * DAY && (end > from * DAY || start >= from * DAY) {
                events.push(event);
            }
        }
    }
    events
}

#[cfg(test)]
mod tests;
