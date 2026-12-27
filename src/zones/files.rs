//! Time zones from the files that Linux and macOS keep. RFC 9636 describes
//! them.

use std::path::{Path, PathBuf};

const FOLDERS: [&str; 2] = ["/usr/share/zoneinfo", "/etc/zoneinfo"];

fn folder() -> Option<&'static Path> {
    FOLDERS.iter().map(Path::new).find(|path| path.is_dir())
}

/// All zones by name, such as `Asia/Tokyo`.
pub fn names() -> Vec<String> {
    let list = folder().and_then(|folder| std::fs::read_to_string(folder.join("zone.tab")).ok());
    list.unwrap_or_default()
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split('\t').nth(2))
        .map(str::to_owned)
        .collect()
}

/// Seconds to add to UTC at that moment, or for `None` where this computer is.
pub fn offset(zone: Option<&str>, utc: i64) -> Option<i64> {
    let file = |name: &str| folder().map(|folder| folder.join(name));
    let path = match zone {
        Some(zone) => file(zone)?,
        None => match std::env::var("TZ") {
            Ok(own) if !own.is_empty() => {
                let own = own.trim_start_matches(':');
                match file(own).filter(|path| path.is_file()) {
                    Some(path) => path,
                    None => return Some(Yearly::read(own)?.offset(utc)),
                }
            }
            _ => PathBuf::from("/etc/localtime"),
        },
    };
    match std::fs::read(path) {
        Ok(bytes) => Zone::read(&bytes)?.offset(utc),
        // Without the file the computer runs on UTC.
        Err(_) => zone.is_none().then_some(0),
    }
}

struct Zone {
    changes: Vec<i64>,
    /// Which offset each change starts.
    kinds: Vec<u8>,
    offsets: Vec<i64>,
    /// After the last change.
    later: Option<Yearly>,
}

impl Zone {
    fn read(bytes: &[u8]) -> Option<Self> {
        let old = Counts::read(bytes)?;
        // Newer files repeat everything with larger numbers.
        let (bytes, counts, width) = if bytes.get(4) == Some(&0) {
            (bytes, old, 4)
        } else {
            let bytes = bytes.get(Counts::SIZE + old.size(4)..)?;
            (bytes, Counts::read(bytes)?, 8)
        };
        let body = bytes.get(Counts::SIZE..)?;
        let (changes, body) = body.split_at_checked(counts.changes * width)?;
        let (kinds, body) = body.split_at_checked(counts.changes)?;
        let (offsets, _) = body.split_at_checked(counts.kinds * 6)?;
        let later = bytes.get(Counts::SIZE + counts.size(width)..)?;
        let later = std::str::from_utf8(later).ok()?.trim();
        Some(Self {
            changes: changes.chunks_exact(width).map(signed).collect(),
            kinds: kinds.to_vec(),
            offsets: offsets
                .as_chunks::<6>()
                .0
                .iter()
                .map(|kind| signed(&kind[..4]))
                .collect(),
            later: match later {
                "" => None,
                later => Some(Yearly::read(later)?),
            },
        })
    }

    fn offset(&self, utc: i64) -> Option<i64> {
        let passed = self.changes.partition_point(|change| *change <= utc);
        if passed == self.changes.len()
            && let Some(later) = &self.later
        {
            return Some(later.offset(utc));
        }
        let kind = match passed.checked_sub(1) {
            Some(last) => usize::from(*self.kinds.get(last)?),
            None => 0,
        };
        self.offsets.get(kind).copied()
    }
}

/// A big-endian number of any length.
fn signed(bytes: &[u8]) -> i64 {
    let first = bytes.first().map_or(0, |byte| i64::from(*byte as i8));
    let rest = bytes.iter().skip(1);
    rest.fold(first, |number, byte| (number << 8) | i64::from(*byte))
}

struct Counts {
    marks: usize,
    leaps: usize,
    changes: usize,
    kinds: usize,
    letters: usize,
}

impl Counts {
    const SIZE: usize = 44;

    fn read(bytes: &[u8]) -> Option<Self> {
        if !bytes.starts_with(b"TZif") {
            return None;
        }
        let count = |index: usize| {
            let at = 20 + index * 4;
            let bytes = bytes.get(at..at + 4)?;
            usize::try_from(signed(bytes)).ok()
        };
        Some(Self {
            marks: count(0)? + count(1)?,
            leaps: count(2)?,
            changes: count(3)?,
            kinds: count(4)?,
            letters: count(5)?,
        })
    }

    fn size(&self, width: usize) -> usize {
        self.changes * (width + 1)
            + self.kinds * 6
            + self.letters
            + self.leaps * (width + 4)
            + self.marks
    }
}

/// A rule that repeats every year, such as `CET-1CEST,M3.5.0,M10.5.0/3`.
struct Yearly {
    offset: i64,
    summer: Option<Summer>,
}

struct Summer {
    offset: i64,
    start: Date,
    end: Date,
}

/// The nth weekday of a month and the time on that day. Week 5 is the last.
struct Date {
    month: i64,
    week: i64,
    weekday: i64,
    time: i64,
}

impl Yearly {
    fn read(text: &str) -> Option<Self> {
        let (west, rest) = duration(after_name(text)?)?;
        let offset = -west;
        if rest.is_empty() {
            return Some(Self {
                offset,
                summer: None,
            });
        }
        let rest = after_name(rest)?;
        let (summer, dates) = match rest.strip_prefix(',') {
            Some(dates) => (offset + 3600, dates),
            None => {
                let (west, rest) = duration(rest)?;
                (-west, rest.strip_prefix(',')?)
            }
        };
        let (start, end) = dates.split_once(',')?;
        Some(Self {
            offset,
            summer: Some(Summer {
                offset: summer,
                start: Date::read(start)?,
                end: Date::read(end)?,
            }),
        })
    }

    fn offset(&self, utc: i64) -> i64 {
        let Some(summer) = &self.summer else {
            return self.offset;
        };
        let year = year_of(utc + self.offset);
        let start = summer.start.seconds(year) - self.offset;
        let end = summer.end.seconds(year) - summer.offset;
        let on = if start < end {
            (start..end).contains(&utc)
        } else {
            !(end..start).contains(&utc)
        };
        if on { summer.offset } else { self.offset }
    }
}

impl Date {
    fn read(text: &str) -> Option<Self> {
        let (day, time) = match text.split_once('/') {
            Some((day, time)) => {
                let (time, rest) = duration(time)?;
                (day, rest.is_empty().then_some(time)?)
            }
            None => (text, 2 * 3600),
        };
        let mut parts = day.strip_prefix('M')?.split('.').map(str::parse);
        let mut part = || parts.next()?.ok();
        Some(Self {
            month: part().filter(|month| (1..=12).contains(month))?,
            week: part().filter(|week| (1..=5).contains(week))?,
            weekday: part().filter(|day| (0..=6).contains(day))?,
            time,
        })
    }

    /// Local seconds since 1970.
    fn seconds(&self, year: i64) -> i64 {
        let first = days(year, self.month);
        let length = days(year, self.month + 1) - first;
        // 1 January 1970 was a Thursday, and weeks start on Sunday.
        let until = (self.weekday - (first + 4)).rem_euclid(7);
        let mut day = until + (self.week - 1) * 7;
        if day >= length {
            day -= 7;
        }
        (first + day) * 86_400 + self.time
    }
}

/// Days from 1970 to the first of a month. Month 13 is the next January.
fn days(year: i64, month: i64) -> i64 {
    // Years from March have the leap day at the end.
    let months = year * 12 + month - 3;
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12));
    let leaps = year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400);
    year * 365 + leaps + (153 * month + 2) / 5 - 719_468
}

fn year_of(seconds: i64) -> i64 {
    let day = seconds.div_euclid(86_400);
    let year = 1970 + day.div_euclid(366);
    let mut later = (year..).take_while(|year| days(*year + 1, 1) <= day);
    later.by_ref().last().map_or(year, |year| year + 1)
}

/// Skips `CET` or `<+03>`.
fn after_name(text: &str) -> Option<&str> {
    if let Some(name) = text.strip_prefix('<') {
        return name.split_once('>').map(|(_, rest)| rest);
    }
    let rest = text.trim_start_matches(|c: char| c.is_ascii_alphabetic());
    (rest.len() < text.len()).then_some(rest)
}

/// `-3:30` in seconds, and what follows it.
fn duration(text: &str) -> Option<(i64, &str)> {
    let (sign, mut rest) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.strip_prefix('+').unwrap_or(text)),
    };
    let mut total = 0;
    for (index, unit) in [3600, 60, 1].into_iter().enumerate() {
        if index > 0 {
            match rest.strip_prefix(':') {
                Some(after) => rest = after,
                None => break,
            }
        }
        let (number, after) = super::number(rest).or_else(|| {
            // Hours can have three digits.
            let (digits, after) = rest.split_at_checked(3)?;
            Some((digits.parse().ok()?, after))
        })?;
        total += number * unit;
        rest = after;
    }
    Some((sign * total, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(rule: &str, utc: i64) -> i64 {
        Yearly::read(rule).unwrap().offset(utc)
    }

    #[test]
    fn days_are_counted_from_1970() {
        assert_eq!(days(1970, 1), 0);
        assert_eq!(days(1970, 13), 365);
        assert_eq!(days(2000, 3), 11_017);
        assert_eq!(days(2026, 12), 20_788);
        assert_eq!(year_of(0), 1970);
        assert_eq!(year_of(-1), 1969);
        assert_eq!(year_of(days(2100, 1) * 86_400 - 1), 2099);
        assert_eq!(year_of(days(2100, 1) * 86_400), 2100);
    }

    #[test]
    fn a_yearly_rule_changes_at_the_right_second() {
        let paris = "CET-1CEST,M3.5.0,M10.5.0/3";
        // 28 March and 31 October 2027, both at 01:00 UTC.
        let (spring, autumn) = (1_806_195_600, 1_824_944_400);
        assert_eq!(at(paris, spring - 1), 3600);
        assert_eq!(at(paris, spring), 7200);
        assert_eq!(at(paris, autumn - 1), 7200);
        assert_eq!(at(paris, autumn), 3600);
        // Summer in the south goes over New Year.
        let auckland = "NZST-12NZDT,M9.5.0,M4.1.0/3";
        assert_eq!(at(auckland, days(2027, 1) * 86_400), 13 * 3600);
        assert_eq!(at(auckland, days(2027, 7) * 86_400), 12 * 3600);
        assert_eq!(at("<+0545>-5:45", 0), 20_700);
        assert_eq!(at("JST-9", 0), 32_400);
    }

    #[test]
    fn broken_rules_and_files_have_no_offset() {
        for rule in [
            "",
            "CET",
            "9",
            "CET-1CEST",
            "CET-1CEST,J60,J300",
            "<+03",
            "A1B,M13.1.0,M1.1.0",
        ] {
            assert!(Yearly::read(rule).is_none(), "{rule}");
        }
        let whole = std::fs::read(folder().unwrap().join("Europe/Stockholm")).unwrap();
        assert!(Zone::read(&whole).is_some());
        for end in 0..whole.len() - 1 {
            let _ = Zone::read(&whole[..end]).and_then(|zone| zone.offset(0));
        }
        assert!(Zone::read(b"not a zone").is_none());
    }
}
