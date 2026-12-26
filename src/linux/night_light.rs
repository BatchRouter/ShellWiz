//! In our own session the window manager does it, so it is only told. Under
//! Cinnamon and GNOME their own service does it, and this stays out of the way.
use crate::{
    night::Night,
    wm::{ours, ours::Ask},
};
use std::time::Duration;

pub fn available() -> bool {
    crate::session::own() && ours::get().is_some()
}

/// Where the city of the time zone is.
pub fn place() -> Option<(f64, f64)> {
    let zone = std::env::var("TZ")
        .ok()
        .filter(|zone| !zone.is_empty())
        .map(|zone| zone.trim_start_matches(':').to_owned())
        .or_else(|| {
            let target = std::fs::read_link("/etc/localtime").ok()?;
            let (_, zone) = target.to_str()?.split_once("zoneinfo/")?;
            Some(zone.to_owned())
        })?;
    let tables = [
        "/usr/share/zoneinfo/zone.tab",
        "/etc/zoneinfo/zone.tab",
        "/usr/share/zoneinfo/zone1970.tab",
    ];
    let table = tables
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())?;
    crate::zone_table::find(&table, &zone)
}

/// What the window manager said about the displays. Only memory is read.
pub fn unable() -> Option<&'static str> {
    let unable = ours::get()?.untinted();
    unable.then_some("This display cannot change its colors.")
}

/// The window manager gives them back itself.
pub fn restore() {}

#[derive(Default)]
pub struct Displays {}

impl Displays {
    /// Returns how soon to tell it again.
    pub fn apply(&mut self, night: &Night, _: i64, _: bool) -> Option<Duration> {
        let ours = ours::get()?;
        if let Err(error) = ours.ask(&Ask::Night(*night)) {
            crate::log(&error);
        }
        if night.preview.is_some() {
            return Some(crate::night::PREVIEW);
        }
        // Again now and then, for a new time zone and new displays.
        night.on.then_some(Duration::from_secs(60))
    }

    pub fn unable(&self) -> Option<&'static str> {
        None
    }
}
