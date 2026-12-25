//! The numbers of the meters on the taskbar, from the kernel.
use super::{Meter, Reading};
use std::{fs, path::PathBuf, sync::OnceLock};

/// The file that says how busy the graphics are, where there is one.
pub(super) fn graphics() -> Option<&'static PathBuf> {
    static FOUND: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOUND
        .get_or_init(|| {
            fs::read_dir("/sys/class/drm")
                .ok()?
                .filter_map(|card| Some(card.ok()?.path().join("device/gpu_busy_percent")))
                .filter(|file| file.is_file())
                .min()
        })
        .as_ref()
}

/// Reads only what is asked for.
pub(super) fn read(wanted: u8) -> Reading {
    let on = |meter: Meter| wanted & meter.bit() != 0;
    let file = |path: &str| fs::read_to_string(path).ok();
    Reading {
        processor: on(Meter::Processor)
            .then(|| processor(&file("/proc/stat")?))
            .flatten(),
        memory: on(Meter::Memory)
            .then(|| memory(&file("/proc/meminfo")?))
            .flatten(),
        graphics: on(Meter::Graphics)
            .then(|| fs::read_to_string(graphics()?).ok()?.trim().parse().ok())
            .flatten(),
        network: on(Meter::Network)
            .then(|| file("/proc/net/dev").map(|text| network(&text)))
            .flatten(),
    }
}

fn processor(stat: &str) -> Option<(u64, u64)> {
    let times: Vec<u64> = stat
        .lines()
        .next()?
        .strip_prefix("cpu ")?
        .split_whitespace()
        // Time of guests is part of the first two already.
        .take(8)
        .filter_map(|time| time.parse().ok())
        .collect();
    let total: u64 = times.iter().sum();
    let idle: u64 = times.iter().skip(3).take(2).sum();
    Some((total - idle, total))
}

fn memory(text: &str) -> Option<(u64, u64)> {
    let value = |name: &str| {
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))?;
        line.split_whitespace().next()?.parse::<u64>().ok()
    };
    let total = value("MemTotal")?;
    let used = total.saturating_sub(value("MemAvailable")?);
    Some((used * 1024, total * 1024))
}

/// Bytes over real network devices. A VPN or container would count twice.
fn network(devices: &str) -> (u64, u64) {
    let mut sums = (0, 0);
    for line in devices.lines() {
        let Some((name, counts)) = line.split_once(':') else {
            continue;
        };
        let real = ["en", "eth", "wl", "ww", "us"];
        if !real.iter().any(|start| name.trim().starts_with(start)) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kernel_files_are_read() {
        let stat = "cpu  100 5 45 800 50 0 10 0 7 0\ncpu0 1 1 1 1\n";
        assert_eq!(processor(stat), Some((160, 1010)));
        assert_eq!(processor("nothing"), None);
        let text = "MemTotal: 1000 kB\nMemAvailable: 400 kB\n";
        assert_eq!(memory(text), Some((600 * 1024, 1000 * 1024)));
        assert_eq!(memory(""), None);
        let devices = "lo: 9 0 0 0 0 0 0 0 9 0\n wlp2s0: 100 1 0 0 0 0 0 0 50 1\n";
        assert_eq!(network(devices), (100, 50));
    }
}
