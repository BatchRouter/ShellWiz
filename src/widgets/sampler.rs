//! The numbers of the system load and network widgets, read every two seconds.
use super::native::{self, Counters};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub const EVERY: Duration = Duration::from_secs(2);
pub const MOST: usize = 45;

#[derive(Default)]
pub struct Sampler {
    last: Option<(Instant, Counters)>,
    pub load: VecDeque<f32>,
    /// Bytes per second in and out.
    pub traffic: VecDeque<(f64, f64)>,
    pub memory: (u64, u64),
}

impl Sampler {
    pub fn sample(&mut self) {
        let now = Instant::now();
        let fresh = |(last, _): (Instant, Counters)| now.duration_since(last) < EVERY;
        if self.last.is_some_and(fresh) {
            return;
        }
        let counters = native::counters();
        self.memory = native::memory();
        if let Some((then, before)) = self.last.replace((now, counters)) {
            self.add(before, counters, now.duration_since(then));
        }
    }

    fn add(&mut self, before: Counters, now: Counters, passed: Duration) {
        let seconds = passed.as_secs_f64();
        // After sleep, one long step would flatten everything.
        if seconds > 30. || seconds == 0. {
            self.load.clear();
            self.traffic.clear();
            return;
        }
        let total = now.total.saturating_sub(before.total).max(1);
        let busy = now.busy.saturating_sub(before.busy);
        keep(&mut self.load, (busy as f32 / total as f32).min(1.));
        let rate = |now: u64, before: u64| now.saturating_sub(before) as f64 / seconds;
        let received = rate(now.received, before.received);
        keep(&mut self.traffic, (received, rate(now.sent, before.sent)));
    }
}

fn keep<T>(values: &mut VecDeque<T>, value: T) {
    values.push_back(value);
    if values.len() > MOST {
        values.pop_front();
    }
}

pub fn rate(bytes: f64) -> String {
    if bytes >= 1e6 {
        format!("{:.1} MB/s", bytes / 1e6)
    } else {
        format!("{:.0} kB/s", bytes / 1e3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_have_a_fitting_unit() {
        assert_eq!(rate(0.), "0 kB/s");
        assert_eq!(rate(52_300.), "52 kB/s");
        assert_eq!(rate(1_250_000.), "1.2 MB/s");
    }

    #[test]
    fn counters_become_shares_and_speeds() {
        let mut sampler = Sampler::default();
        let before = Counters::default();
        let now = Counters {
            busy: 25,
            total: 100,
            received: 4000,
            sent: 2000,
        };
        sampler.add(before, now, Duration::from_secs(2));
        assert_eq!(sampler.load, [0.25]);
        assert_eq!(sampler.traffic, [(2000., 1000.)]);
        sampler.add(before, now, Duration::from_secs(60));
        assert!(sampler.load.is_empty() && sampler.traffic.is_empty());
    }
}
