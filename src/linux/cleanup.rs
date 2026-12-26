//! Clean up: temporary files are found, moved aside for 30 days and then
//! deleted. Whenever it is not certain that a file may go, it stays.
#[path = "cleanup/fsx.rs"]
mod fsx;
#[path = "cleanup/places.rs"]
mod places;
#[path = "cleanup/running.rs"]
mod running;
#[path = "cleanup/scan.rs"]
mod scan;
#[path = "cleanup/store.rs"]
mod store;
#[cfg(test)]
#[path = "cleanup/tests/mod.rs"]
mod tests;
#[path = "cleanup/trash.rs"]
mod trash;

pub use places::{Places, day_text, now};
pub use running::Running;
pub use scan::{Group, Item, Kind, scan};
pub use store::{Back, Cleaned, Row, Rows, bring_back, clean, free, rows};

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const DAY: i64 = 86_400;
/// How long a cleaned up file can be brought back.
pub const KEPT_DAYS: i64 = 30;

/// Once a day, on its own thread: what has been kept for 30 days goes.
pub fn start() {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let thread = std::thread::Builder::new().name("cleanup".into());
    let _ = thread.spawn(|| {
        let mut looked = None;
        loop {
            // A sleeping computer does not count the hours, so the date is compared.
            let today = now().div_euclid(DAY);
            if looked != Some(today) {
                looked = Some(today);
                if let Some(places) = Places::system() {
                    for message in store::purge_due(&places, now()) {
                        shellwiz::log(&message);
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(3600));
        }
    });
}
