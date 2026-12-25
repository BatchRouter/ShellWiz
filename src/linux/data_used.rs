//! Counts the data of each network, from the counters of the kernel. One
//! reading a minute, on a thread that sleeps in between.
#[path = "data_used/count.rs"]
pub mod count;

use crate::control;
use count::{Counted, Sample};
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use zbus::zvariant::OwnedObjectPath;

const EVERY: Duration = Duration::from_secs(60);
/// The counters of the kernel go on without us, so a file that is a little
/// old loses nothing until the computer restarts.
const SAVE: Duration = Duration::from_secs(600);
const FILE: &str = "data-used.json";
const SERVICE: &str = "org.freedesktop.NetworkManager";

static STARTED: AtomicBool = AtomicBool::new(false);
/// What was counted, and when the file last had all of it. Whoever holds this
/// is also the only one who reads, writes or removes the file.
static KEPT: Mutex<Option<(Counted, Instant)>> = Mutex::new(None);

fn kept() -> MutexGuard<'static, Option<(Counted, Instant)>> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn start() {
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let thread = std::thread::Builder::new().name("data-used".into());
    let _ = thread.spawn(|| {
        loop {
            tick(false);
            std::thread::sleep(EVERY);
        }
    });
}

/// The last reading, when the program ends.
pub fn finish() {
    if STARTED.load(Ordering::Acquire) {
        tick(true);
    }
}

fn file() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join(FILE))
}

pub fn today() -> String {
    let now = shellwiz::native::local_time();
    format!("{:04}-{:02}-{:02}", now.year, now.month, now.day)
}

pub fn load() -> Counted {
    if let Some((counted, _)) = &*kept() {
        return counted.clone();
    }
    from_file()
}

fn from_file() -> Counted {
    let text = file().and_then(|file| fs::read_to_string(file).ok());
    Counted::read(&text.unwrap_or_default())
}

pub fn forget() -> Result<(), String> {
    let mut kept = kept();
    *kept = None;
    let Some(file) = file() else { return Ok(()) };
    match fs::remove_file(file) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err("The counted data could not be deleted.".to_owned())
        }
        _ => Ok(()),
    }
}

/// The switch, as it was saved. It can be changed in more than one place.
fn switched_on(saved: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(saved)
        .ok()
        .and_then(|saved| saved.get("appearance")?.get("count_data")?.as_bool())
        .unwrap_or(true)
}

fn tick(last: bool) {
    let saved = shellwiz::settings_dir()
        .and_then(|folder| fs::read_to_string(folder.join("desktop.json")).ok());
    if !switched_on(&saved.unwrap_or_default()) {
        let _ = forget();
        return;
    }
    let boot = fs::read_to_string(at("proc/sys/kernel/random/boot_id")).unwrap_or_default();
    let samples = samples();
    let mut kept = kept();
    let Some(file) = file() else { return };
    let (mut now, saved) = match kept.take() {
        Some((counted, saved)) => (counted, Some(saved)),
        None => (from_file(), None),
    };
    now.add(boot.trim(), &today(), &samples);
    let due = last || saved.is_none_or(|saved| saved.elapsed() >= SAVE);
    if due && let Err(error) = save(&file, &now) {
        crate::log(&format!("Data used was not saved: {error}"));
    }
    let saved = saved.filter(|_| !due).unwrap_or_else(Instant::now);
    *kept = Some((now, saved));
}

/// A whole file or the one before, also when the computer stops halfway.
fn save(file: &Path, counted: &Counted) -> io::Result<()> {
    let folder = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(folder)?;
    let draft = file.with_extension("json.new");
    let mut handle = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&draft)?;
    handle.write_all(&serde_json::to_vec(counted)?)?;
    handle.sync_data()?;
    fs::rename(draft, file)
}

/// The test box puts made-up files elsewhere. Only debug builds listen.
fn at(path: &str) -> PathBuf {
    cfg!(debug_assertions)
        .then(|| std::env::var_os("SHELLWIZ_HW_ROOT"))
        .flatten()
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
        .join(path)
}

/// Only real devices. Bridges, tunnels and the like carry the same bytes again.
fn samples() -> Vec<Sample> {
    let names = names();
    let devices = fs::read_dir(at("sys/class/net")).into_iter().flatten();
    devices
        .flatten()
        .filter_map(|entry| {
            let folder = entry.path();
            if !folder.join("device").exists() {
                return None;
            }
            let device = entry.file_name().to_string_lossy().into_owned();
            let number = |file: &str| {
                let text = fs::read_to_string(folder.join(file)).ok()?;
                text.trim().parse::<u64>().ok()
            };
            let kind = if folder.join("wireless").exists() {
                "Wi-Fi"
            } else if device.starts_with("ww") {
                "Mobile network"
            } else {
                "Cable"
            };
            Some(Sample {
                index: u32::try_from(number("ifindex")?).ok()?,
                received: number("statistics/rx_bytes")?,
                sent: number("statistics/tx_bytes")?,
                network: names
                    .iter()
                    .find(|(on, _)| *on == device)
                    .map(|(_, name)| name.clone()),
                device,
                kind,
            })
        })
        .collect()
}

/// Each connected device with the name of its connection. Empty without the
/// network service.
fn names() -> Vec<(String, String)> {
    let ask = || -> zbus::Result<Vec<(String, String)>> {
        let bus = control::system_bus()?;
        let properties =
            |path: &str, interface: &str| control::properties(&bus, SERVICE, path, interface);
        let paths = |values: &control::Properties, name: &str| {
            let value = values.get(name).and_then(|value| value.try_clone().ok());
            value
                .and_then(|value| Vec::<OwnedObjectPath>::try_from(value).ok())
                .unwrap_or_default()
        };
        let text = |values: &control::Properties, name: &str| {
            let value = values.get(name).and_then(|value| value.try_clone().ok());
            value
                .and_then(|value| String::try_from(value).ok())
                .unwrap_or_default()
        };
        let root = properties("/org/freedesktop/NetworkManager", SERVICE)?;
        let mut found = Vec::new();
        for active in paths(&root, "ActiveConnections") {
            let interface = "org.freedesktop.NetworkManager.Connection.Active";
            let Ok(connection) = properties(&active, interface) else {
                continue;
            };
            let name = text(&connection, "Id");
            for device in paths(&connection, "Devices") {
                let interface = "org.freedesktop.NetworkManager.Device";
                if let Ok(device) = properties(&device, interface)
                    && !name.is_empty()
                {
                    found.push((text(&device, "Interface"), name.clone()));
                }
            }
        }
        Ok(found)
    };
    ask().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counting_is_on_until_it_is_turned_off() {
        assert!(switched_on(""));
        assert!(switched_on("{\"appearance\":{}}"));
        assert!(switched_on("half {"));
        assert!(!switched_on("{\"appearance\":{\"count_data\":false}}"));
    }

    #[test]
    fn the_file_is_written_whole_and_only_for_its_owner() {
        use std::os::unix::fs::PermissionsExt;
        let folder = std::env::temp_dir().join(format!("data-used-{}", std::process::id()));
        let file = folder.join(FILE);
        save(&file, &Counted::default()).unwrap();
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(Counted::read(&text), Counted::default());
        fs::remove_dir_all(folder).unwrap();
    }
}
