//! Short codes that become longer text in other apps. Nothing listens before
//! there is a code, and never while codes are turned off.

#[cfg(target_os = "linux")]
#[path = "linux/codes.rs"]
mod native;
#[cfg(windows)]
#[path = "codes/windows.rs"]
mod native;
#[cfg(not(any(target_os = "linux", windows)))]
#[path = "codes/none.rs"]
mod native;

#[path = "codes/fill.rs"]
pub(crate) mod fill;
#[path = "codes/keeper.rs"]
pub(crate) mod keeper;
#[path = "codes/page.rs"]
mod page;
#[path = "codes/rules.rs"]
pub(crate) mod rules;
#[path = "codes/store.rs"]
pub(crate) mod store;

#[cfg(windows)]
pub use native::run_listener;
pub use page::Card;

use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
};
use store::Saved;

const UNREADABLE: &str = "The saved codes cannot be read, so they stay as they are.";
const UNSAVED: &str = "The codes could not be saved.";

#[derive(Default)]
struct State {
    /// Read once, when first asked for.
    saved: Option<Result<Saved, ()>>,
    /// Goes up with every change.
    revision: u64,
    /// The change that the listener was started for.
    listening: u64,
    listener: Option<native::Listener>,
    /// Why nothing is listening, or what went wrong last.
    problem: Option<&'static str>,
}

static STATE: Mutex<State> = Mutex::new(State {
    saved: None,
    revision: 1,
    listening: 0,
    listener: None,
    problem: None,
});

/// Held while the file is written.
static FILE: Mutex<()> = Mutex::new(());

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn path() -> Option<PathBuf> {
    // Tests must not read the codes of the person.
    if cfg!(test) {
        return None;
    }
    shellwiz::settings_dir().map(|folder| folder.join("short-codes.json"))
}

fn read() -> Result<Saved, ()> {
    let Some(path) = path() else {
        return Ok(Saved::default());
    };
    store::load(&path).map_err(|_| crate::log("The short codes cannot be read."))
}

/// Starts or stops listening. It costs next to nothing when nothing changed,
/// so the taskbar asks in every frame.
pub fn follow() {
    let mut now = state();
    native::follow(&mut now.listener);
    if now.listening == now.revision {
        return;
    }
    now.listening = now.revision;
    let saved = now.saved.get_or_insert_with(read).clone();
    let old = now.listener.take();
    // Dropping and starting it can wait for another thread that asks here.
    drop(now);
    drop(old);
    let Some(saved) = saved.ok().filter(Saved::active) else {
        return;
    };
    if !native::supported() {
        return;
    }
    let started = native::Listener::start(&saved);
    let mut now = state();
    match started {
        Ok(listener) => {
            now.listener = Some(listener);
            now.problem = None;
        }
        Err(error) => {
            crate::log(&error);
            now.problem = Some("Codes cannot be replaced in other apps right now.");
        }
    }
}

/// The codes as they are, or why they cannot be shown.
pub fn saved() -> Result<Saved, &'static str> {
    let mut now = state();
    now.saved
        .get_or_insert_with(read)
        .clone()
        .map_err(|()| UNREADABLE)
}

/// Changes the codes, and writes them down.
pub fn change(edit: impl FnOnce(&mut Saved)) {
    let mut now = state();
    let Some(Ok(saved)) = &mut now.saved else {
        return;
    };
    edit(saved);
    now.revision += 1;
    drop(now);
    let Some(path) = path() else {
        return;
    };
    thread::spawn(move || {
        let _turn = FILE.lock().unwrap_or_else(PoisonError::into_inner);
        // The newest, also when an older change writes last.
        let saved = state().saved.clone();
        if let Some(Ok(saved)) = saved
            && store::save(&path, &saved).is_err()
        {
            crate::log(UNSAVED);
            state().problem = Some(UNSAVED);
        }
    });
}

pub fn problem() -> Option<&'static str> {
    state().problem
}

pub fn supported() -> bool {
    native::supported()
}
