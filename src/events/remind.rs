//! A notification ten minutes before an event, for those who turn it on.
use super::Soon;
use crate::{civil, notices, timers};
use std::time::Duration;

const BEFORE: i64 = 10 * 60;
/// How often the calendar is read again.
const AGAIN: i64 = 5 * 60;

#[derive(Default)]
pub struct Reminders {
    /// The choice as last read.
    on: Option<bool>,
    read_at: i64,
    coming: Vec<Soon>,
    told: Vec<Soon>,
}

/// Those to tell now, and when the next one is to be told.
fn due(coming: &[Soon], told: &[Soon], now: i64) -> (Vec<Soon>, Option<i64>) {
    let waiting = coming.iter().filter(|soon| !told.contains(soon));
    let mut tell = Vec::new();
    let mut next: Option<i64> = None;
    for soon in waiting {
        let at = soon.start - BEFORE;
        if at > now {
            next = Some(next.map_or(at, |next| next.min(at)));
        } else if soon.start > now && !tell.contains(soon) {
            tell.push(soon.clone());
        }
    }
    (tell, next)
}

impl Reminders {
    pub fn changed(&mut self) {
        self.on = None;
        self.read_at = 0;
    }

    pub fn coming(&mut self, coming: Vec<Soon>) {
        // What has begun needs no memory.
        self.told
            .retain(|told| coming.iter().any(|soon| soon == told));
        self.coming = coming;
    }

    /// Says what is near. Returns when to look again, in seconds since 1970.
    pub fn tick(&mut self, now: i64, twelve: bool) -> Option<i64> {
        let on = *self.on.get_or_insert_with(|| super::settings().remind);
        if !on {
            self.coming.clear();
            return None;
        }
        let offset = |utc| crate::zones::offset_of(None, utc).unwrap_or(0);
        let here = now + offset(now);
        if (now - self.read_at).abs() >= AGAIN {
            self.read_at = now;
            read(here.div_euclid(civil::DAY));
        }
        let (tell, next) = due(&self.coming, &self.told, here);
        for soon in tell {
            let title = if soon.title.is_empty() {
                "Event"
            } else {
                &soon.title
            };
            let body = format!("Begins at {}.", civil::clock_text(soon.start, twelve));
            notices::post("Calendar", title, &body, 1, &[], None);
            self.told.push(soon);
        }
        let next = next.map(|next| civil::moment(next, offset));
        Some(next.map_or(now + AGAIN, |next| next.min(now + AGAIN)))
    }
}

/// Reads today and tomorrow beside the thread that rings.
fn read(today: i64) {
    let _ = std::thread::Builder::new()
        .name("reminders".into())
        .spawn(move || {
            // Not at once after a sign-in, when the services are still busy.
            std::thread::sleep(Duration::from_millis(500));
            let events = super::load(today, 2).events.into_iter();
            let soon = events.filter(|event| !event.all_day).map(|event| Soon {
                start: event.start,
                title: event.title,
            });
            timers::coming(soon.collect());
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_event_is_told_once_ten_minutes_before() {
        let soon = |start| Soon {
            start,
            title: "x".into(),
        };
        let coming = [soon(1000), soon(1000), soon(5000), soon(100)];
        let (tell, next) = due(&coming, &[], 400);
        assert_eq!(tell.len(), 1);
        assert_eq!(next, Some(5000 - BEFORE));
        assert!(due(&coming, &tell, 500).0.is_empty());
        // One that has begun is not told.
        assert!(due(&coming, &[], 1001).0.is_empty());
    }
}
