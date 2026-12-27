//! What is counted, and how one reading of the counters becomes bytes per day.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Today and the 59 days before.
pub const DAYS: i64 = 60;

/// One network device as it is now.
#[derive(Clone, Debug)]
pub struct Sample {
    pub device: String,
    /// The number the kernel gave the device. A new one means new counters.
    pub index: u32,
    pub received: u64,
    pub sent: u64,
    /// The name of the network, while the device is connected.
    pub network: Option<String>,
    /// What to call it when it never had a name.
    pub kind: &'static str,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Last {
    index: u32,
    received: u64,
    sent: u64,
    #[serde(default)]
    network: Option<String>,
}

/// Bytes received and sent.
pub type Bytes = (u64, u64);

/// The file: the counters as they were last seen, and the bytes of each day.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counted {
    /// The start of the computer that the counters belong to.
    boot: String,
    last: BTreeMap<String, Last>,
    /// Day, then network.
    pub days: BTreeMap<String, BTreeMap<String, Bytes>>,
}

impl Counted {
    /// A broken or half-written file starts over.
    pub fn read(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }

    /// Takes in one reading. `today` is written as `2026-12-25`.
    pub fn add(&mut self, boot: &str, today: &str, samples: &[Sample]) {
        // Nothing is known about what came before the first reading.
        let first = self.boot.is_empty();
        let restarted = self.boot != boot;
        if restarted {
            for last in self.last.values_mut() {
                (last.received, last.sent) = (0, 0);
            }
        }
        boot.clone_into(&mut self.boot);
        for sample in samples {
            let before = self.last.get(&sample.device);
            let went_on = before.filter(|last| {
                !restarted
                    && last.index == sample.index
                    && sample.received >= last.received
                    && sample.sent >= last.sent
            });
            // Counters that started over hold everything since they did.
            let (received, sent) = went_on.map_or((sample.received, sample.sent), |last| {
                (sample.received - last.received, sample.sent - last.sent)
            });
            let known = before.and_then(|last| last.network.clone());
            let network = sample.network.clone().or(known);
            if !first && (received > 0 || sent > 0) {
                let name = network.clone().unwrap_or_else(|| sample.kind.to_owned());
                let day = self.days.entry(today.to_owned()).or_default();
                let total = day.entry(name).or_default();
                total.0 = total.0.saturating_add(received);
                total.1 = total.1.saturating_add(sent);
            }
            let now = Last {
                index: sample.index,
                received: sample.received,
                sent: sample.sent,
                network,
            };
            self.last.insert(sample.device.clone(), now);
        }
        self.forget_old(today);
    }

    fn forget_old(&mut self, today: &str) {
        let Some(today) = number(today) else { return };
        self.days
            .retain(|day, _| number(day).is_some_and(|day| day > today - DAYS));
    }

    /// Each network with its bytes of today and of this month, most used first.
    pub fn networks(&self, today: &str) -> Vec<(String, Bytes, Bytes)> {
        let month = today.get(..8).unwrap_or(today);
        let mut found: BTreeMap<&str, (Bytes, Bytes)> = BTreeMap::new();
        for (day, networks) in &self.days {
            for (name, &(received, sent)) in networks {
                let (now, all) = found.entry(name).or_default();
                if day == today {
                    *now = (received, sent);
                }
                if day.starts_with(month) {
                    all.0 = all.0.saturating_add(received);
                    all.1 = all.1.saturating_add(sent);
                }
            }
        }
        let mut found: Vec<_> = found
            .into_iter()
            .map(|(name, (now, month))| (name.to_owned(), now, month))
            .collect();
        found.sort_by_key(|(_, _, month)| std::cmp::Reverse(month.0.saturating_add(month.1)));
        found
    }

    /// The last `count` days of one network, the oldest first.
    pub fn by_day(&self, network: &str, today: &str, count: i64) -> Vec<(String, u64)> {
        let Some(today) = number(today) else {
            return Vec::new();
        };
        (today - count + 1..=today)
            .map(|day| {
                let day = written(day);
                let bytes = self.days.get(&day).and_then(|names| names.get(network));
                let total = bytes.map_or(0, |&(received, sent)| received.saturating_add(sent));
                (day, total)
            })
            .collect()
    }
}

/// Days since 1970 of a day written as `2026-12-25`.
fn number(day: &str) -> Option<i64> {
    let mut parts = day.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || !(0..10_000).contains(&year) {
        return None;
    }
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    Some(era * 146_097 + days - 719_468)
}

fn written(number: i64) -> String {
    let days = number + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let day = of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(received: u64, network: Option<&str>) -> Sample {
        Sample {
            device: "wlan0".into(),
            index: 3,
            received,
            sent: received / 10,
            network: network.map(str::to_owned),
            kind: "Wi-Fi",
        }
    }

    fn got(counted: &Counted, day: &str, network: &str) -> u64 {
        let names = counted.days.get(day);
        names.and_then(|n| n.get(network)).map_or(0, |b| b.0)
    }

    const DAY: &str = "2026-12-25";

    #[test]
    fn what_was_there_before_the_first_reading_is_not_counted() {
        let mut counted = Counted::default();
        counted.add("a", DAY, &[card(5000, Some("Home"))]);
        assert!(counted.days.is_empty());
        counted.add("a", DAY, &[card(8000, Some("Home"))]);
        assert_eq!(got(&counted, DAY, "Home"), 3000);
    }

    #[test]
    fn counters_that_start_over_count_from_nothing() {
        let mut counted = Counted::default();
        counted.add("a", DAY, &[card(5000, Some("Home"))]);
        // After a restart, also when the new counter is already higher.
        counted.add("b", DAY, &[card(6000, Some("Home"))]);
        assert_eq!(got(&counted, DAY, "Home"), 6000);
        // After sleep, when the driver was loaded again.
        counted.add("b", DAY, &[card(100, Some("Home"))]);
        assert_eq!(got(&counted, DAY, "Home"), 6100);
        // Plugged in again.
        let mut again = card(400, Some("Home"));
        again.index = 9;
        counted.add("b", DAY, &[again]);
        assert_eq!(got(&counted, DAY, "Home"), 6500);
    }

    #[test]
    fn a_device_that_appears_later_is_counted_from_its_start() {
        let mut counted = Counted::default();
        counted.add("a", DAY, &[]);
        counted.add("a", DAY, &[card(700, None)]);
        assert_eq!(got(&counted, DAY, "Wi-Fi"), 700);
    }

    #[test]
    fn each_network_and_day_has_its_own_bytes() {
        let mut counted = Counted::default();
        counted.add("a", DAY, &[card(0, Some("Home"))]);
        counted.add("a", DAY, &[card(100, Some("Home"))]);
        counted.add("a", "2026-12-26", &[card(300, Some("Cafe"))]);
        // Disconnected: the rest belongs to the network it had.
        counted.add("a", "2026-12-26", &[card(350, None)]);
        assert_eq!(got(&counted, DAY, "Home"), 100);
        assert_eq!(got(&counted, "2026-12-26", "Cafe"), 250);
        let networks = counted.networks("2026-12-26");
        assert_eq!(networks[0].0, "Cafe");
        assert_eq!((networks[1].1, networks[1].2), ((0, 0), (100, 10)));
        let days = counted.by_day("Cafe", "2026-12-26", 3);
        assert_eq!(days.len(), 3);
        assert_eq!(days[2], ("2026-12-26".to_owned(), 275));
        assert_eq!(days[0], ("2026-12-24".to_owned(), 0));
        // A new month begins with nothing.
        assert_eq!(counted.networks("2027-01-01")[0].2, (0, 0));
    }

    #[test]
    fn only_sixty_days_are_kept() {
        let mut counted = Counted::default();
        counted.add("a", "2026-10-26", &[card(0, Some("Home"))]);
        counted.add("a", "2026-10-26", &[card(1, Some("Home"))]);
        counted.add("a", "2026-10-27", &[card(2, Some("Home"))]);
        counted.add("a", DAY, &[card(3, Some("Home"))]);
        let days: Vec<_> = counted.days.keys().cloned().collect();
        assert_eq!(days, ["2026-10-27", DAY]);
    }

    #[test]
    fn days_are_numbered_and_written_back() {
        assert_eq!(number("1970-01-01"), Some(0));
        for day in ["2024-02-29", "2026-12-31", "2027-03-01"] {
            assert_eq!(written(number(day).unwrap()), day);
        }
        assert_eq!(number("2027-01-01"), number("2026-12-31").map(|d| d + 1));
        for bad in ["", "2026-13-01", "2026-12", "a-b-c"] {
            assert_eq!(number(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_broken_file_starts_over() {
        let mut counted = Counted::default();
        counted.add("a", DAY, &[card(5, Some("Home"))]);
        counted.add("a", DAY, &[card(9, Some("Home"))]);
        let text = serde_json::to_string(&counted).unwrap();
        assert_eq!(Counted::read(&text), counted);
        for bad in ["", "{", &text[..text.len() / 2], "[1]", "\0\0\0"] {
            assert_eq!(Counted::read(bad), Counted::default(), "{bad}");
        }
    }
}
