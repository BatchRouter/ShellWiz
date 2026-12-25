//! Numbers for the desktop widgets.
use std::fs;

/// Counters since the computer started.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Counters {
    pub busy: u64,
    pub total: u64,
    pub received: u64,
    pub sent: u64,
}

pub fn counters() -> Counters {
    let (busy, total) = processor(&fs::read_to_string("/proc/stat").unwrap_or_default());
    let (received, sent) = network(&fs::read_to_string("/proc/net/dev").unwrap_or_default());
    Counters {
        busy,
        total,
        received,
        sent,
    }
}

/// Used and total memory in bytes.
pub fn memory() -> (u64, u64) {
    parse_memory(&fs::read_to_string("/proc/meminfo").unwrap_or_default())
}

fn processor(stat: &str) -> (u64, u64) {
    let times: Vec<u64> = stat
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("cpu "))
        .unwrap_or_default()
        .split_whitespace()
        // Time of guests is part of the first two already.
        .take(8)
        .filter_map(|time| time.parse().ok())
        .collect();
    let total: u64 = times.iter().sum();
    let idle: u64 = times.iter().skip(3).take(2).sum();
    (total - idle, total)
}

/// Bytes over real network devices. A VPN or container would count twice.
fn network(devices: &str) -> (u64, u64) {
    let mut sums = (0, 0);
    for line in devices.lines() {
        let Some((name, counts)) = line.split_once(':') else {
            continue;
        };
        if !["en", "eth", "wl", "ww", "us"]
            .iter()
            .any(|start| name.trim().starts_with(start))
        {
            continue;
        }
        let counts: Vec<u64> = counts
            .split_whitespace()
            .filter_map(|count| count.parse().ok())
            .collect();
        sums.0 += counts.first().copied().unwrap_or(0);
        sums.1 += counts.get(8).copied().unwrap_or(0);
    }
    sums
}

fn parse_memory(text: &str) -> (u64, u64) {
    let value = |name: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
            .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
            .unwrap_or(0)
            * 1024
    };
    let total = value("MemTotal");
    (total.saturating_sub(value("MemAvailable")), total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_are_read_from_the_kernel() {
        let stat = "cpu  100 5 45 800 50 0 10 0 7 0\ncpu0 1 1 1 1\n";
        assert_eq!(processor(stat), (160, 1010));
        assert_eq!(processor(""), (0, 0));
        let devices = "Inter-|   Receive\n face |bytes\n    lo: 9 0 0 0 0 0 0 0 9 0\n  wlp2s0: 100 1 0 0 0 0 0 0 50 1 0\n  tun0: 7 0 0 0 0 0 0 0 7 0\n";
        assert_eq!(network(devices), (100, 50));
        let memory = "MemTotal:       1000 kB\nMemFree: 1 kB\nMemAvailable:    400 kB\n";
        assert_eq!(parse_memory(memory), (600 * 1024, 1000 * 1024));
    }
}
