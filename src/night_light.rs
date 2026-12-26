//! Night light where no service of the system does it: in our own session, and
//! on Windows. A thread keeps the displays right and the choices stored.
use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError, mpsc},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

use eframe::egui::Context;

use crate::night::{self, Night, Turn};

#[cfg_attr(target_os = "linux", path = "linux/night_light.rs")]
#[cfg_attr(windows, path = "night_light/windows.rs")]
#[cfg_attr(not(any(target_os = "linux", windows)), path = "night_light/none.rs")]
mod native;

/// The warmest the slider goes. Windows refuses stronger tints: `windows.rs`.
// 3400 K is worked out from the 32768 rule, which `windows.rs` knows only from memory of other tools.
pub const WARMEST: u16 = if cfg!(windows) { 3400 } else { 1700 };

/// What the page and the tile show.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub night: Night,
    pub turn: Turn,
    /// It is warmer than day right now.
    pub warm: bool,
    /// What the clock of this computer adds to UTC at the moment of `turn`.
    pub offset: i64,
    /// Why some display stays as it is.
    pub unable: Option<&'static str>,
}

struct Shared {
    view: View,
    preview_since: Option<Instant>,
}

struct Keeper {
    shared: Mutex<Shared>,
    changed: mpsc::Sender<bool>,
}

static KEEPER: OnceLock<Keeper> = OnceLock::new();

/// Whether this is ours to do. Elsewhere the service of the desktop does it,
/// and two must never fight.
pub fn available() -> bool {
    native::available()
}

fn file() -> Option<PathBuf> {
    Some(shellwiz::settings_dir()?.join("night.json"))
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_secs() as i64)
}

fn lock(shared: &Mutex<Shared>) -> MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts to keep the displays right. Only the first call does something.
pub fn start(ctx: &Context) {
    // Tests draw the page without touching this computer.
    if cfg!(test) || !available() || KEEPER.get().is_some() {
        return;
    }
    let (changed, changes) = mpsc::channel();
    let night = Night::default();
    let view = View {
        night,
        turn: Turn::Stays,
        warm: false,
        offset: 0,
        unable: None,
    };
    let keeper = Keeper {
        shared: Mutex::new(Shared {
            view,
            preview_since: None,
        }),
        changed,
    };
    if KEEPER.set(keeper).is_err() {
        return;
    }
    let ctx = ctx.clone();
    let spawned = std::thread::Builder::new()
        .name("night light".into())
        .spawn(move || keep(&changes, &ctx));
    if let Err(error) = spawned {
        crate::log(&format!("Night light does not run: {error}"));
    }
}

/// What it is like now. Nothing before `start`.
pub fn view() -> Option<View> {
    let keeper = KEEPER.get()?;
    let mut view = lock(&keeper.shared).view;
    view.unable = view.unable.or_else(native::unable);
    Some(view)
}

/// Takes a choice of the person.
pub fn set(night: Night) {
    let Some(keeper) = KEEPER.get() else { return };
    let mut shared = lock(&keeper.shared);
    shared.preview_since = night.preview.map(|_| Instant::now());
    let stored = |night: Night| Night {
        preview: None,
        ..night
    };
    let save = stored(shared.view.night) != stored(night);
    shared.view.night = night;
    drop(shared);
    let _ = keeper.changed.send(save);
}

fn load() -> Night {
    let text = file().and_then(|path| std::fs::read_to_string(path).ok());
    let mut night: Night = text
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    night.preview = None;
    night.warmth = night.warmth.clamp(WARMEST, night::DAY);
    night
}

fn save(night: Night) {
    let night = Night {
        place: None,
        preview: None,
        ..night
    };
    let Some(path) = file() else { return };
    let text = serde_json::to_vec(&night).unwrap_or_default();
    if let Err(error) = crate::looks::save(&path, &text) {
        crate::log(&format!("The night light was not saved: {error}"));
    }
}

fn keep(changes: &mpsc::Receiver<bool>, ctx: &Context) {
    let Some(keeper) = KEEPER.get() else { return };
    let loaded = load();
    lock(&keeper.shared).view.night = loaded;
    let mut displays = native::Displays::default();
    let mut unsaved = false;
    loop {
        let night = {
            let mut shared = lock(&keeper.shared);
            if shared
                .preview_since
                .is_some_and(|since| since.elapsed() >= night::PREVIEW)
            {
                shared.view.night.preview = None;
                shared.preview_since = None;
            }
            // Asked each time, so travel is noticed.
            shared.view.night.place = native::place();
            shared.view.night
        };
        let pause = displays.apply(&night, now(), crate::motion::allowed());
        let turn = night::turn(&night, now(), &|utc| {
            crate::zones::offset_of(None, utc).unwrap_or(0)
        });
        let moment = match turn {
            Turn::Until(moment) | Turn::Starts(moment) => moment,
            Turn::Stays => now(),
        };
        let offset = crate::zones::offset_of(None, moment).unwrap_or(0);
        let warm = night::temperature(&night, now(), &|utc| {
            crate::zones::offset_of(None, utc).unwrap_or(0)
        }) < night::DAY;
        {
            let mut shared = lock(&keeper.shared);
            let view = &mut shared.view;
            let before = (view.turn, view.warm, view.unable);
            (view.turn, view.warm, view.offset) = (turn, warm, offset);
            view.unable = displays.unable();
            if before != (view.turn, view.warm, view.unable) {
                ctx.request_repaint();
            }
        }
        // While a hand is on the slider nothing is stored.
        if unsaved && night.preview.is_none() {
            save(lock(&keeper.shared).view.night);
            unsaved = false;
        }
        let heard = match pause {
            Some(pause) => changes.recv_timeout(pause),
            None => changes
                .recv()
                .map_err(|_| mpsc::RecvTimeoutError::Disconnected),
        };
        match heard {
            Ok(changed) => unsaved |= changed,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        // Only the newest choice counts.
        unsaved |= changes.try_iter().fold(false, |any, changed| any | changed);
    }
}

/// Gives the displays their own colors back before the program ends.
pub fn stop() {
    native::restore();
}
