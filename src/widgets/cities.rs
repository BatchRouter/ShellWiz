//! The list of other cities. The world clock on the desktop, the calendar and
//! the settings share it, so it is read again and again beside the screen.
use super::{layout::Stored, native, world::World};
use eframe::egui::Context;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Another window may have changed the list by then.
const OLD: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Known {
    list: Option<Vec<String>>,
    read: Option<Instant>,
    /// Counts our own changes, so that an older reading is not taken.
    changes: u32,
    reading: bool,
}

fn known() -> MutexGuard<'static, Known> {
    static KNOWN: Mutex<Known> = Mutex::new(Known {
        list: None,
        read: None,
        changes: 0,
        reading: false,
    });
    KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The list as last read. `None` before the first reading is done.
pub fn latest(ctx: &Context) -> Option<Vec<String>> {
    let mut known = known();
    let stale = known.read.is_none_or(|read| read.elapsed() > OLD);
    // Unit tests must not read the files of whoever runs them.
    if stale && !known.reading && !cfg!(test) {
        known.reading = true;
        let changes = known.changes;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let path = native::file("widgets.json");
            let list = path.map(|path| Stored::load(&path).cities);
            let mut known = self::known();
            known.reading = false;
            known.read = Some(Instant::now());
            if known.changes == changes && known.list != list {
                known.list = list;
                ctx.request_repaint();
            }
        });
    }
    known.list.clone()
}

/// The list as far as it is known, without reading.
pub fn peek() -> Option<Vec<String>> {
    known().list.clone()
}

/// Takes a list that somebody has just changed, without keeping it.
pub fn changed(list: &[String]) {
    let mut known = known();
    known.list = Some(list.to_vec());
    known.read = Some(Instant::now());
    known.changes += 1;
}

/// Takes the list and writes it beside the screen.
pub fn set(list: Vec<String>) {
    changed(&list);
    std::thread::spawn(move || {
        let Some(path) = native::file("widgets.json") else {
            return;
        };
        let mut stored = Stored::load(&path);
        stored.cities = list;
        if native::replace(&path, &stored.write()).is_err() {
            eprintln!("ShellWiz: the list of cities could not be saved.");
        }
    });
}

/// The time in each city, asked once a minute.
#[derive(Default)]
pub struct Clocks(World);

impl Clocks {
    /// Each city with what its clock says.
    pub fn of(&mut self, ctx: &Context, cities: &[String], twelve: bool) -> Vec<(String, String)> {
        self.0.times(ctx, cities, twelve)
    }
}
