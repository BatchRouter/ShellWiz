//! Reads drives and recorders away from the screen, and changes them.
use super::{State, drives, state, used};
use crate::control;
use crate::pages::disks::shared::{self, What};
use crate::pages::permissions::shared::{Kind, uses};
use eframe::egui::Context;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Once, OnceLock};
use std::time::Duration;

const SOURCE: &str = "@DEFAULT_SOURCE@";
const PACTL_TIME: Duration = Duration::from_secs(3);

static DRIVES_ON: AtomicBool = AtomicBool::new(false);
static USES_ON: AtomicBool = AtomicBool::new(false);
static USES_RUNNING: AtomicBool = AtomicBool::new(false);
static WAKE: OnceLock<Sender<()>> = OnceLock::new();

/// Reads the drives again.
pub fn refresh() {
    if let Some(wake) = WAKE.get() {
        let _ = wake.send(());
    }
}

fn read_drives(ctx: &Context) {
    let found = shared::read();
    let sticks = found.as_ref().map(drives::sticks).unwrap_or_default();
    let changed = {
        let mut state = state();
        let changed = state.sticks != sticks;
        state.sticks = sticks;
        state.disks = found.ok();
        changed
    };
    if changed {
        ctx.request_repaint();
    }
}

/// Listens to the disk service from the first time the sign is wanted.
pub fn drives(ctx: &Context, on: bool) {
    if DRIVES_ON.swap(on, Ordering::AcqRel) == on {
        return;
    }
    if !on {
        state().sticks.clear();
        return;
    }
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        let (wake, asked) = mpsc::channel();
        let _ = WAKE.set(wake.clone());
        shared::watch("tray", move || {
            let _ = wake.send(());
        });
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            while asked.recv().is_ok() {
                // Signals come in bursts.
                std::thread::sleep(Duration::from_millis(200));
                while asked.try_recv().is_ok() {}
                if DRIVES_ON.load(Ordering::Acquire) {
                    read_drives(&ctx);
                }
            }
        });
    });
    refresh();
}

fn pactl(arguments: &[&str]) -> Result<String, String> {
    control::run("pactl", arguments, PACTL_TIME)
}

fn muted() -> bool {
    pactl(&["get-source-mute", SOURCE]).is_ok_and(|answer| used::muted(&answer))
}

fn keep(ctx: &Context, change: impl FnOnce(&mut State)) {
    let changed = {
        let mut state = state();
        let before = (state.uses.clone(), state.muted);
        change(&mut state);
        before != (state.uses.clone(), state.muted)
    };
    if changed {
        ctx.request_repaint();
    }
}

/// Asks every two seconds who records. Nothing runs while the sign is off.
pub fn recorders(ctx: &Context, on: bool) {
    USES_ON.store(on, Ordering::Release);
    if !on {
        state().uses.clear();
        return;
    }
    if USES_RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        while USES_ON.load(Ordering::Acquire) {
            let found = uses().unwrap_or_default();
            let silent = found.iter().any(|used| used.kind == Kind::Microphone) && muted();
            if USES_ON.load(Ordering::Acquire) {
                keep(&ctx, |state| {
                    state.uses = found;
                    state.muted = silent;
                });
            }
            std::thread::sleep(Duration::from_secs(2));
        }
        USES_RUNNING.store(false, Ordering::Release);
    });
}

pub fn mute(ctx: &Context, on: bool) {
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let done = pactl(&["set-source-mute", SOURCE, if on { "1" } else { "0" }]);
        let now = muted();
        keep(&ctx, |state| state.muted = now);
        state().message = done
            .is_err()
            .then(|| "The microphone could not be changed.".to_owned());
        ctx.request_repaint();
    });
}

/// Does one thing with a drive and says how it went.
fn work(
    ctx: &Context,
    id: String,
    job: impl FnOnce(&str) -> Result<String, String> + Send + 'static,
) {
    {
        let mut state = state();
        if state.busy.is_some() {
            return;
        }
        state.busy = Some(id.clone());
        state.message = None;
    }
    let ctx = ctx.clone();
    std::thread::spawn(move || {
        let done = job(&id);
        read_drives(&ctx);
        let mut state = state();
        state.busy = None;
        state.message = Some(done.unwrap_or_else(|why| why)).filter(|text| !text.is_empty());
        ctx.request_repaint();
    });
}

fn run(id: &str, what: What) -> Result<(), String> {
    let seen = {
        let state = state();
        let disks = state.disks.as_ref();
        disks.and_then(|disks| shared::identity(disks, id))
    };
    let seen = seen.ok_or("The drive is no longer there.")?;
    shared::run(&seen, id, what)
}

pub fn remove(ctx: &Context, stick: &drives::Stick) {
    let name = stick.name.clone();
    work(ctx, stick.id.clone(), move |id| {
        run(id, What::Eject)?;
        Ok(format!("You can pull out {name} now."))
    });
}

pub fn open(ctx: &Context, stick: &drives::Stick) {
    let (folder, connect) = (stick.folder.clone(), stick.connect.clone());
    work(ctx, stick.id.clone(), move |id| {
        let folder = match (folder, connect) {
            (Some(folder), _) => folder,
            (None, Some(part)) => {
                run(id, What::Connect(part))?;
                let found = shared::read()?;
                let sticks = drives::sticks(&found);
                let now = sticks.into_iter().find(|stick| stick.id == id);
                now.and_then(|stick| stick.folder)
                    .ok_or("The drive could not be opened.")?
            }
            (None, None) => return Err("The drive could not be opened.".into()),
        };
        shared::open(&folder)?;
        Ok(String::new())
    });
}
