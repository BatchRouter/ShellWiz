//! The last things that were copied. They stay in memory, and only pinned ones
//! are saved. Nothing is read while this is off.

#[cfg(target_os = "linux")]
#[path = "linux/clips.rs"]
mod native;
#[cfg(windows)]
#[path = "clips/windows.rs"]
mod native;
#[cfg(not(any(target_os = "linux", windows)))]
#[path = "clips/none.rs"]
mod native;

#[path = "clips/list.rs"]
mod list;
#[path = "clips/panel.rs"]
mod panel;
#[path = "clips/pins.rs"]
mod pins;
#[path = "clips/skip.rs"]
mod skip;

use list::{Content, History, Picture};
pub use panel::{opened, show as panel};
use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::SystemTime,
};

/// What the system part hands over.
enum Copied {
    Text(String),
    #[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
    Png(Vec<u8>),
}

struct State {
    history: History,
    on: bool,
    listener: Option<native::Listener>,
    /// Why nothing is listening, or what went wrong last.
    problem: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State {
    history: History::new(),
    on: false,
    listener: None,
    problem: None,
});

/// Held while the file of the pins is read or written.
static PINS: Mutex<()> = Mutex::new(());

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Starts or stops listening. It costs next to nothing when nothing changed,
/// so the taskbar asks in every frame.
pub fn follow(on: bool) {
    let mut now = state();
    if now.on == on {
        return;
    }
    now.on = on;
    now.problem = None;
    if !on {
        now.history.forget();
        let listener = now.listener.take();
        drop(now);
        drop(listener);
        return;
    }
    match native::Listener::start() {
        Ok(listener) => now.listener = Some(listener),
        Err(error) => {
            crate::log(&error);
            now.problem = Some(error);
        }
    }
    drop(now);
    thread::spawn(|| {
        // A pin made meanwhile must not be written over the saved ones.
        let _turn = PINS.lock().unwrap_or_else(PoisonError::into_inner);
        let saved = pins::path().map_or_else(Vec::new, |path| pins::load(&path));
        let saved: Vec<_> = saved.into_iter().filter_map(content).collect();
        let mut now = state();
        if now.on {
            now.history.restore(saved, SystemTime::now());
        }
    });
}

fn content(copied: Copied) -> Option<Content> {
    match copied {
        Copied::Text(text) => Some(Content::Text(text.into())),
        Copied::Png(png) => Picture::read(png).map(|picture| Content::Picture(picture.into())),
    }
}

/// Something was copied. Called away from the drawing. An open panel draws
/// itself again soon enough to show it.
#[cfg_attr(not(any(target_os = "linux", windows)), allow(dead_code))]
fn copied(copied: Copied) {
    let Some(content) = content(copied) else {
        return;
    };
    let mut now = state();
    if now.on {
        now.history.add(content, SystemTime::now());
    }
}

/// Puts a text on the clipboard, also while the history is off.
#[cfg(target_os = "linux")]
pub fn put(text: &str) -> Result<(), String> {
    /// Kept, because the text is gone with the one who offers it.
    static OWN: Mutex<Option<native::Listener>> = Mutex::new(None);
    let listening = state().listener.clone();
    let listener = match listening {
        Some(listener) => listener,
        None => {
            let mut own = OWN.lock().unwrap_or_else(PoisonError::into_inner);
            match &*own {
                Some(listener) => listener.clone(),
                None => own.insert(native::Listener::start()?).clone(),
            }
        }
    };
    listener.offer(&Content::Text(text.into()))
}

/// Whether the screen is locked.
#[cfg(target_os = "linux")]
pub fn locked() -> bool {
    native::locked()
}

/// Writes the pinned ones, away from the drawing.
fn save_pins() {
    thread::spawn(|| {
        // One at a time, and each writes how it is by then.
        let _turn = PINS.lock().unwrap_or_else(PoisonError::into_inner);
        let (on, pinned) = {
            let now = state();
            (now.on, now.history.pinned())
        };
        let Some(path) = pins::path().filter(|_| on) else {
            return;
        };
        if let Err(error) = pins::save(&path, &pinned) {
            crate::log(&format!("Pinned copies were not saved: {error}"));
            state().problem = Some("The pinned entries could not be saved.".into());
        }
    });
}
