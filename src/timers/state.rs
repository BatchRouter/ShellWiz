//! What is kept about timers, alarms and the stopwatch, and what is due.
use crate::civil::{self, DAY};
use serde::{Deserialize, Serialize};

/// An alarm that passed longer ago than this is missed and does not ring.
pub const LATE: i64 = 10 * 60;
/// A timer that ended longer ago than this only says when it ended.
const TIMER_LATE: i64 = 60;
pub const SNOOZE: u32 = 5;
pub const MOST: usize = 20;
pub const MOST_LAPS: usize = 50;
pub const LONGEST_MINUTES: u32 = 24 * 60;

/// The offset of this computer's zone at a moment.
pub type Offset<'a> = &'a dyn Fn(i64) -> i64;

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Timer {
    pub id: u64,
    /// Empty for one without a name.
    pub name: String,
    pub minutes: u32,
    /// Seconds since 1970.
    pub ends: i64,
    /// An alarm that was put off.
    pub alarm: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Alarm {
    pub id: u64,
    pub name: String,
    /// Minutes after midnight.
    pub at: u16,
    /// Bit 0 is Monday. No bit is once.
    pub days: u8,
    pub on: bool,
    /// When it rings next, as what the clock will say then. It stays the same
    /// time when the zone of the computer changes.
    pub next: i64,
    /// When it last passed without ringing.
    pub missed: Option<i64>,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stopwatch {
    /// Milliseconds since 1970, while it runs.
    pub since: Option<i64>,
    /// Milliseconds counted before the last pause.
    pub before: i64,
    pub laps: Vec<i64>,
}

impl Stopwatch {
    pub fn counted(&self, now_ms: i64) -> i64 {
        self.before + self.since.map_or(0, |since| (now_ms - since).max(0))
    }

    pub fn start_or_pause(&mut self, now_ms: i64) {
        if self.since.is_some() {
            self.before = self.counted(now_ms);
            self.since = None;
        } else {
            self.since = Some(now_ms);
        }
    }

    pub fn lap(&mut self, now_ms: i64) {
        if self.since.is_some() && self.laps.len() < MOST_LAPS {
            self.laps.push(self.counted(now_ms));
        }
    }
}

/// Something that is up.
#[derive(Clone, PartialEq, Debug)]
pub struct Due {
    /// What the clock said or will say: the local time it was meant for.
    pub local: i64,
    pub name: String,
    pub alarm: bool,
    pub minutes: u32,
    /// Too late to ring.
    pub late: bool,
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub timers: Vec<Timer>,
    pub alarms: Vec<Alarm>,
    pub stopwatch: Stopwatch,
    pub last_id: u64,
}

/// The first time after `after` (a local time) on one of the days that is
/// still to come.
pub fn next_time(at: u16, days: u8, after: i64, now: i64, offset: Offset) -> i64 {
    let first = after.div_euclid(DAY);
    // A week and a day, and one more where the clock skips the time.
    for day in first..first + 16 {
        if days != 0 && days & (1 << civil::weekday(day)) == 0 {
            continue;
        }
        let local = day * DAY + i64::from(at) * 60;
        if local > after && civil::moment(local, offset) > now {
            return local;
        }
    }
    (first + 1) * DAY + i64::from(at) * 60
}

impl State {
    fn id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }

    pub fn add_timer(&mut self, name: &str, minutes: u32, now: i64) -> bool {
        if minutes == 0 || minutes > LONGEST_MINUTES || self.timers.len() >= MOST {
            return false;
        }
        let id = self.id();
        self.timers.push(Timer {
            id,
            name: name.to_owned(),
            minutes,
            ends: now + i64::from(minutes) * 60,
            alarm: false,
        });
        true
    }

    pub fn add_alarm(&mut self, name: &str, at: u16, days: u8, now: i64, offset: Offset) -> bool {
        if at >= 24 * 60 || self.alarms.len() >= MOST {
            return false;
        }
        let id = self.id();
        self.alarms.push(Alarm {
            id,
            name: name.trim().chars().take(60).collect(),
            at,
            days,
            on: true,
            next: next_time(at, days, now + offset(now) - DAY, now, offset),
            missed: None,
        });
        true
    }

    pub fn turn(&mut self, id: u64, on: bool, now: i64, offset: Offset) {
        if let Some(alarm) = self.alarms.iter_mut().find(|alarm| alarm.id == id) {
            alarm.on = on;
            alarm.missed = None;
            if on {
                let from = now + offset(now) - DAY;
                alarm.next = next_time(alarm.at, alarm.days, from, now, offset);
            }
        }
    }

    pub fn remove(&mut self, id: u64) {
        self.timers.retain(|timer| timer.id != id);
        self.alarms.retain(|alarm| alarm.id != id);
    }

    /// When the next thing is up, in seconds since 1970.
    pub fn next_due(&self, offset: Offset) -> Option<i64> {
        let timers = self.timers.iter().map(|timer| timer.ends);
        let alarms = self.alarms.iter().filter(|alarm| alarm.on);
        timers
            .chain(alarms.map(|alarm| civil::moment(alarm.next, offset)))
            .min()
    }

    /// Takes what is up at `now`. Timers leave the list, and alarms move on to
    /// their next day.
    pub fn take_due(&mut self, now: i64, offset: Offset) -> Vec<Due> {
        let mut due = Vec::new();
        self.timers.retain(|timer| {
            if timer.ends > now {
                return true;
            }
            due.push(Due {
                local: timer.ends + offset(timer.ends),
                name: timer.name.clone(),
                alarm: timer.alarm,
                minutes: timer.minutes,
                late: now - timer.ends > TIMER_LATE,
            });
            false
        });
        for alarm in self.alarms.iter_mut().filter(|alarm| alarm.on) {
            let moment = civil::moment(alarm.next, offset);
            if moment > now {
                continue;
            }
            let late = now - moment > LATE;
            alarm.missed = late.then_some(alarm.next);
            due.push(Due {
                local: alarm.next,
                name: alarm.name.clone(),
                alarm: true,
                minutes: 0,
                late,
            });
            if alarm.days == 0 {
                alarm.on = false;
            } else {
                alarm.next = next_time(alarm.at, alarm.days, alarm.next, now, offset);
            }
        }
        due
    }
}

/// `07:30` or `7.30`, in minutes after midnight.
pub fn read_time(text: &str) -> Option<u16> {
    let text = text.trim();
    let (hour, minute) = text.split_once([':', '.']).or_else(|| {
        text.len()
            .checked_sub(2)
            .and_then(|at| text.split_at_checked(at))
    })?;
    let number = |part: &str, most: u16| {
        let digits = part.len() <= 2 && part.bytes().all(|byte| byte.is_ascii_digit());
        part.parse::<u16>().ok().filter(|n| digits && *n <= most)
    };
    (minute.len() == 2).then_some(number(hour, 23)? * 60 + number(minute, 59)?)
}

/// Minutes as typed.
pub fn read_minutes(text: &str) -> Option<u32> {
    let minutes = text.trim().parse().ok()?;
    (1..=LONGEST_MINUTES).contains(&minutes).then_some(minutes)
}

/// The minutes of `timer 10`, as typed in search.
pub fn asked(query: &str) -> Option<u32> {
    let mut words = query.split_whitespace();
    let timer = words.next()?.eq_ignore_ascii_case("timer");
    let minutes = read_minutes(words.next()?.trim_end_matches('m'))?;
    let unit = words
        .next()
        .is_none_or(|word| matches!(word.to_lowercase().as_str(), "min" | "minute" | "minutes"));
    (timer && unit && words.next().is_none()).then_some(minutes)
}

/// Seconds as `4:09` or `1:02:03`.
pub fn left(seconds: i64) -> String {
    let seconds = seconds.max(0);
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

/// Milliseconds as `4:09.3`.
pub fn counted(milliseconds: i64) -> String {
    format!(
        "{}.{}",
        left(milliseconds / 1000),
        milliseconds % 1000 / 100
    )
}

#[cfg(test)]
mod tests;
