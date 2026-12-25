//! What the desktop widgets ask of the system: numbers, files and a way for
//! Settings to start their edit mode.
use eframe::egui::Context;
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Once,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::Duration,
};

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

pub fn file(name: &str) -> Option<PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join(name))
}

/// The old file stays whole until the new one is on the disk.
pub fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    static DRAFT: AtomicU32 = AtomicU32::new(0);
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let number = DRAFT.fetch_add(1, Ordering::Relaxed);
    let draft = path.with_extension(format!("{}-{number}.tmp", std::process::id()));
    let written = fs::File::create(&draft)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_data()))
        .and_then(|()| fs::rename(&draft, path));
    if written.is_err() {
        let _ = fs::remove_file(&draft);
    }
    written
}

static EDIT: AtomicBool = AtomicBool::new(false);

/// Left by one of our processes for the one that draws the desktop.
fn request() -> Option<PathBuf> {
    let folder = shellwiz::native::absolute("XDG_RUNTIME_DIR")?;
    Some(folder.join("shellwiz-edit-widgets"))
}

/// Starts the edit mode, from any of our windows.
pub fn ask_to_edit() {
    EDIT.store(true, Ordering::Relaxed);
    std::thread::spawn(|| {
        if let Some(path) = request()
            && let Err(error) = fs::write(path, "")
        {
            crate::log(&format!("Edit widgets: {error}"));
        }
    });
}

/// Draws the desktop again when another window asks for the edit mode.
pub fn follow(ctx: &Context) {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // A request from before the desktop was there is old news.
            if let Some(path) = request() {
                let _ = fs::remove_file(path);
            }
            loop {
                std::thread::sleep(Duration::from_millis(300));
                if request().is_some_and(|path| fs::remove_file(path).is_ok()) {
                    EDIT.store(true, Ordering::Relaxed);
                }
                if EDIT.load(Ordering::Relaxed) {
                    ctx.request_repaint();
                }
            }
        });
    });
}

/// Whether somebody has asked for the edit mode since the last call.
pub fn asked() -> bool {
    EDIT.swap(false, Ordering::Relaxed)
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

    #[test]
    fn a_file_is_replaced_whole_and_leaves_no_draft() {
        let folder = std::env::temp_dir().join(format!("shellwiz-replace-{}", std::process::id()));
        let path = folder.join("notes.txt");
        replace(&path, b"first").unwrap();
        replace(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }
}
