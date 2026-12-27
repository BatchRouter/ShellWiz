//! The disk service of the system, UDisks.
#[path = "disks/act.rs"]
mod act;
#[path = "disks/format.rs"]
mod format;
#[path = "disks/read.rs"]
mod read;
#[path = "disks/system.rs"]
mod system;

use super::types::Disks;
use crate::control;
pub use act::run;
use shellwiz::catalog::Entry;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use zbus::blocking::{Connection, MessageIterator};

fn objects(bus: &Connection) -> zbus::Result<read::Objects> {
    bus.call_method(
        Some(read::SERVICE),
        "/org/freedesktop/UDisks2",
        Some("org.freedesktop.DBus.ObjectManager"),
        "GetManagedObjects",
        &(),
    )?
    .body()
    .deserialize()
}

pub fn read() -> Result<Disks, String> {
    let objects = control::system_bus()
        .and_then(|bus| objects(&bus))
        .map_err(|_| "The drives cannot be read on this computer.".to_owned())?;
    let kernel = system::read();
    let (mounts, swaps) = kernel.clone().unwrap_or_default();
    let mut disks = read::disks(&objects, &mounts, &swaps, system::below);
    disks.lost |= kernel.is_none();
    Ok(disks)
}

/// Shows a mounted folder in the files app.
pub fn open(folder: &str) -> Result<(), String> {
    launch(&Entry {
        label: folder.to_owned(),
        path: folder.into(),
        kind: shellwiz::catalog::Kind::Folder,
    })
}

pub fn launch(entry: &Entry) -> Result<(), String> {
    shellwiz::catalog::launch(entry)
}

/// The app for changing parts, when it is installed.
pub fn partition_app() -> Option<Entry> {
    shellwiz::catalog::apps()
        .into_iter()
        .find(|app| app.label.eq_ignore_ascii_case("DiskWiz"))
}

static CHANGES: AtomicU64 = AtomicU64::new(0);

/// Counts up whenever the service says that something about the drives changed.
pub fn changes() -> u64 {
    CHANGES.load(Ordering::Relaxed)
}

type Wake = Box<dyn Fn() + Send>;

/// Listens from the first time on, and calls each listener after a change. A
/// later one with the same name takes the place of the earlier one.
pub fn watch(name: &'static str, wake: impl Fn() + Send + 'static) {
    static WAKES: Mutex<BTreeMap<&str, Wake>> = Mutex::new(BTreeMap::new());
    static STARTED: std::sync::Once = std::sync::Once::new();
    if let Ok(mut wakes) = WAKES.lock() {
        wakes.insert(name, Box::new(wake));
    }
    STARTED.call_once(|| {
        std::thread::spawn(move || -> zbus::Result<()> {
            let bus = Connection::system()?;
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .sender(read::SERVICE)?
                .build();
            for _ in MessageIterator::for_match_rule(rule, &bus, None)?.flatten() {
                CHANGES.fetch_add(1, Ordering::Relaxed);
                if let Ok(wakes) = WAKES.lock() {
                    wakes.values().for_each(|wake| wake());
                }
            }
            Ok(())
        });
    });
}
