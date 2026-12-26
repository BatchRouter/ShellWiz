//! The weather where the person says they are. Nothing is sent anywhere before
//! they have said yes.
mod data;
mod fetch;
pub(crate) mod places;
mod sign;
mod store;
mod view;

use super::{layout::Size, *};
use data::Cached;
use eframe::egui::{Context, Ui};
use places::City;
use std::{
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use store::{Files, Settings, Unit};

/// Settings may have changed it by then.
const OLD: Duration = Duration::from_secs(2);

pub fn size(size: Size) -> Vec2 {
    of_size(
        size,
        [vec2(188., 152.), vec2(WIDTH, 196.), vec2(320., 324.)],
    )
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_secs())
}

/// Whether the person has said yes. Reads a file, so not while drawing.
pub fn allowed() -> bool {
    Files::own().is_some_and(|files| files.settings().allowed == Some(true))
}

/// The switch of the Privacy page. Off takes away what was kept. Not while
/// drawing.
pub fn allow(on: bool) -> Result<(), String> {
    let failed = || "The choice could not be saved.".to_owned();
    let files = Files::own().ok_or_else(failed)?;
    let _turn = store::lock();
    let mut settings = files.settings();
    settings.allowed = Some(on);
    files.store(settings).map_err(|_| failed())
}

/// Where the region measures in miles, it reads Fahrenheit.
fn fahrenheit_region() -> bool {
    let answer = std::process::Command::new("locale")
        .args(["-k", "LC_MEASUREMENT"])
        .output();
    answer.is_ok_and(|answer| imperial(&String::from_utf8_lossy(&answer.stdout)))
}

fn imperial(answer: &str) -> bool {
    answer.lines().any(|line| line.trim() == "measurement=2")
}

/// What was read from the files.
#[derive(Clone, Default, PartialEq)]
struct Seen {
    settings: Settings,
    cached: Option<Cached>,
    /// Seconds from UTC at the place, when it has a time zone.
    offset: Option<i64>,
    fahrenheit: bool,
}

fn key(city: &City) -> [String; 2] {
    [data::cut(city.lat), data::cut(city.lon)]
}

fn read(files: &Files) -> Seen {
    static REGION: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    places::load();
    let settings = files.settings();
    let place = settings.place.as_ref();
    let cached = place.and_then(|city| {
        let [lat, lon] = key(city);
        files.cached(&lat, &lon)
    });
    let zone = place.map(|city| city.zone.as_str());
    let zone = zone.filter(|zone| !zone.is_empty());
    Seen {
        cached,
        offset: zone.and_then(|zone| crate::zones::offset(zone, now() as i64)),
        fahrenheit: match settings.unit {
            Unit::Region => *REGION.get_or_init(fahrenheit_region),
            unit => unit == Unit::Fahrenheit,
        },
        settings,
    }
}

/// Asks once, when the person still wants it, and keeps what comes back.
fn update(files: &Files) {
    let mut cached;
    let [lat, lon] = {
        let _turn = store::lock();
        let settings = files.settings();
        let Some(city) = settings.place.filter(|_| settings.allowed == Some(true)) else {
            return;
        };
        let [lat, lon] = key(&city);
        cached = files.cached(&lat, &lon).unwrap_or_default();
        if now() < data::next_ask(Some(&cached), now()) {
            return;
        }
        (cached.lat, cached.lon) = (lat.clone(), lon.clone());
        cached.asked = now();
        // Kept before asking, so that nothing that goes wrong asks again at once.
        if files.keep(cached.clone()).is_err() {
            return;
        }
        [lat, lon]
    };
    // Without a forecast there is nothing to hold an unchanged one against.
    let since = cached
        .modified
        .as_deref()
        .filter(|_| !cached.hours.is_empty());
    let answer = fetch::ask(&lat, &lon, since);
    cached.no_tool = answer == Err(fetch::Failure::NoTool);
    if let Ok(answer) = answer {
        let hours = if answer.unchanged {
            Some(std::mem::take(&mut cached.hours))
        } else {
            data::parse(&answer.body)
        };
        match hours {
            Some(hours) => {
                cached.hours = hours;
                cached.answered = now().max(cached.asked);
                cached.expires = answer.expires.unwrap_or(0);
                cached.modified = answer.modified.or(cached.modified);
            }
            None => crate::log("The weather answer could not be read."),
        }
    }
    let _turn = store::lock();
    // Turned off while we asked: nothing of it is kept.
    if files.settings().allowed == Some(true)
        && let Err(error) = files.keep(cached)
    {
        crate::log(&format!("The weather could not be saved: {error}"));
    }
}

#[derive(Default)]
pub struct Weather {
    seen: Option<Seen>,
    reading: Option<Receiver<(Seen, bool)>>,
    read: Option<Instant>,
    fetching: Option<Receiver<()>>,
    /// A choice is being written, and asking waits for it.
    writing: bool,
    failed: bool,
    typed: String,
}

impl Weather {
    /// Reads and writes beside the screen.
    fn job(&mut self, ctx: &Context, change: Option<Settings>) {
        let (send, read_back) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let Some(files) = Files::own() else {
                return;
            };
            let mut saved = true;
            if let Some(settings) = change {
                let _turn = store::lock();
                saved = files.store(settings).is_ok();
            }
            let _ = send.send((read(&files), saved));
            ctx.request_repaint();
        });
        self.reading = Some(read_back);
        self.read = Some(Instant::now());
    }

    fn follow(&mut self, ctx: &Context) {
        if let Some((seen, saved)) = self.reading.as_ref().and_then(|r| r.try_recv().ok()) {
            self.reading = None;
            self.writing = false;
            self.failed |= !saved;
            self.seen = Some(seen);
        }
        if self
            .fetching
            .as_ref()
            .is_some_and(|done| !matches!(done.try_recv(), Err(mpsc::TryRecvError::Empty)))
        {
            self.fetching = None;
            self.read = None;
            // A reading that began before the answer came is out of date.
            if !self.writing {
                self.reading = None;
            }
        }
        // Tests draw without reading the files of whoever runs them.
        let stale = self.read.is_none_or(|read| read.elapsed() > OLD);
        if stale && self.reading.is_none() && !cfg!(test) {
            self.job(ctx, None);
        }
        let Some(seen) = &self.seen else {
            return;
        };
        let wanted = seen.settings.allowed == Some(true) && seen.settings.place.is_some();
        if !wanted || self.writing || self.fetching.is_some() || self.reading.is_some() {
            return;
        }
        let due = data::next_ask(seen.cached.as_ref(), now());
        if due <= now() {
            let (send, done) = mpsc::channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                if let Some(files) = Files::own() {
                    update(&files);
                }
                let _ = send.send(());
                ctx.request_repaint();
            });
            self.fetching = Some(done);
        }
        // Also once a minute, so that the hours move on.
        ctx.request_repaint_after(Duration::from_secs(due.saturating_sub(now()).clamp(5, 60)));
    }

    fn change(&mut self, ctx: &Context, change: impl FnOnce(&mut Settings)) {
        let Some(seen) = &mut self.seen else {
            return;
        };
        change(&mut seen.settings);
        let settings = seen.settings.clone();
        seen.cached = None;
        self.writing = true;
        self.failed = false;
        self.job(ctx, Some(settings));
        ctx.request_repaint();
    }

    pub fn show(&mut self, ui: &mut Ui, rect: Rect, size: Size, twelve: bool, editing: bool) {
        self.follow(ui.ctx());
        card(ui.painter(), rect, false);
        let Some(seen) = self.seen.clone() else {
            line(ui.painter(), rect, 20., "Weather", "");
            return;
        };
        let settings = &seen.settings;
        let title = match (&settings.place, settings.allowed) {
            (Some(city), Some(true)) if !editing => city.name.as_str(),
            _ => "Weather",
        };
        line(ui.painter(), rect, 20., title, "");
        match settings.allowed {
            None => view::question(ui, rect).map_or((), |yes| {
                self.change(ui.ctx(), |settings| settings.allowed = Some(yes));
            }),
            Some(false) => {
                if view::off(ui, rect) {
                    self.change(ui.ctx(), |settings| settings.allowed = None);
                }
            }
            Some(true) if editing || settings.place.is_none() => {
                if let Some(city) = view::search(ui, rect, size, &mut self.typed) {
                    self.typed.clear();
                    self.change(ui.ctx(), |settings| settings.place = Some(city));
                }
                if editing && let Some(unit) = view::units(ui, rect, settings.unit) {
                    self.change(ui.ctx(), |settings| settings.unit = unit);
                }
                if editing && size == Size::Large {
                    view::named(ui.painter(), rect);
                }
            }
            Some(true) => {
                let asking = self.fetching.is_some();
                view::forecast(ui.painter(), rect, size, &seen, asking, twelve);
            }
        }
        if self.failed {
            view::warning(ui.painter(), rect, "The choice could not be saved.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn miles_mean_fahrenheit() {
        assert!(imperial("measurement=2\n"));
        assert!(!imperial("measurement=1\n"));
        assert!(!imperial(""));
    }

    #[test]
    fn nothing_is_asked_without_a_yes() {
        let folder = std::env::temp_dir().join(format!("shellwiz-ask-{}", std::process::id()));
        let files = Files::in_folder(&folder);
        for allowed in [None, Some(false)] {
            let settings = Settings {
                allowed,
                place: Some(City {
                    name: "A".into(),
                    zone: String::new(),
                    lat: 1.,
                    lon: 2.,
                }),
                unit: Unit::Region,
            };
            files.store(settings).unwrap();
            update(&files);
            // Asking would have been noted first.
            assert_eq!(files.cached("1.00", "2.00"), None);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
