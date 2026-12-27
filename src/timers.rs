//! Timers, alarms and the stopwatch. One thread of the taskbar keeps them,
//! waits on the clock of the system and says when something is up. It never
//! wakes the computer from sleep.
use crate::events;
use eframe::egui::{Context, ViewportId};
use state::{Due, State};
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{SystemTime, UNIX_EPOCH},
};

mod alarm_clock;
pub mod panel;
mod ring;
pub mod state;

const FILE: &str = "timers.json";

type Change = Box<dyn FnOnce(&mut State, i64, state::Offset) + Send>;

enum Message {
    Change(Change),
    /// A button of a notification, by the number of the ringing.
    Answer(u64, String),
    /// What the calendar has soon, to remind of.
    Coming(Vec<events::Soon>),
    /// The choice for reminders changed.
    Calendar,
}

#[derive(Default)]
struct Shared {
    state: State,
    /// The file is there and cannot be read, so nothing is written over it.
    unreadable: bool,
    failed: bool,
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
static SEND: OnceLock<(Sender<Message>, alarm_clock::Waker)> = OnceLock::new();
static TWELVE: AtomicBool = AtomicBool::new(false);

fn shared() -> MutexGuard<'static, Shared> {
    let shared = SHARED.get_or_init(Mutex::default);
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |passed| passed.as_millis() as i64)
}

pub fn now() -> i64 {
    now_ms() / 1000
}

fn offset(utc: i64) -> i64 {
    crate::zones::offset_of(None, utc).unwrap_or(0)
}

/// Whether this program keeps the timers. Other taskbars do not offer them.
pub fn serving() -> bool {
    SEND.get().is_some()
}

/// What is kept, as it is now.
pub fn snapshot() -> State {
    shared().state.clone()
}

/// The sentence to show when something is wrong with the file.
pub fn problem() -> Option<&'static str> {
    let shared = shared();
    if shared.unreadable {
        Some("The saved alarms could not be read.")
    } else {
        shared.failed.then_some("The alarms could not be saved.")
    }
}

fn send(message: Message) {
    if let Some((sender, waker)) = SEND.get()
        && sender.send(message).is_ok()
    {
        waker.wake();
    }
}

/// Changes what is kept, away from the screen.
pub fn change(change: impl FnOnce(&mut State, i64, state::Offset) + Send + 'static) {
    send(Message::Change(Box::new(change)));
}

pub fn start_timer(minutes: u32) {
    change(move |state, now, _| {
        state.add_timer("", minutes, now);
    });
}

/// What the calendar has soon, to remind of.
pub fn coming(events: Vec<events::Soon>) {
    send(Message::Coming(events));
}

/// The calendar's choices changed.
pub fn calendar_changed() {
    send(Message::Calendar);
}

/// Seconds left of the timer that ends first, for the sign beside the clock.
pub fn running() -> Option<i64> {
    if !serving() {
        return None;
    }
    let ends = shared().state.timers.iter().map(|timer| timer.ends).min()?;
    Some((ends * 1000 - now_ms() + 999).div_euclid(1000).max(0))
}

pub fn use_12_hours(twelve: bool) {
    TWELVE.store(twelve, Ordering::Relaxed);
}

fn file() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join(FILE))
}

/// `None` when there is a file that cannot be read.
fn read(path: &Path) -> Option<State> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).ok(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(State::default()),
        Err(_) => None,
    }
}

fn save() {
    let (state, unreadable) = {
        let shared = shared();
        (shared.state.clone(), shared.unreadable)
    };
    if unreadable {
        return;
    }
    let done = file().is_some_and(|path| crate::learned::store(&path, &state).is_ok());
    shared().failed = !done;
}

/// Reads what was kept and starts the thread. Called once, by the taskbar that
/// also shows notifications.
pub fn start(ctx: &Context) {
    let Ok((alarm_clock, waker)) = alarm_clock::new() else {
        crate::log("Timers and alarms are unavailable.");
        return;
    };
    let (sender, messages) = mpsc::channel();
    if SEND.set((sender, waker)).is_err() {
        return;
    }
    let ctx = ctx.clone();
    let _ = std::thread::Builder::new()
        .name("timers".into())
        .spawn(move || run(&ctx, &messages, alarm_clock));
}

fn run(ctx: &Context, messages: &Receiver<Message>, clock: alarm_clock::AlarmClock) {
    match file().and_then(|path| read(&path)) {
        Some(state) => shared().state = state,
        None => shared().unreadable = true,
    }
    ctx.request_repaint_of(ViewportId::ROOT);
    let mut ringing = ring::Ringing::default();
    let mut reminders = events::remind::Reminders::default();
    loop {
        let mut changed = false;
        for message in messages.try_iter() {
            match message {
                Message::Change(change) => {
                    change(&mut shared().state, now(), &offset);
                    changed = true;
                }
                Message::Answer(ring, key) => {
                    if let Some(snooze) = ringing.answer(ring, &key) {
                        snooze_timer(snooze);
                        changed = true;
                    }
                }
                Message::Coming(events) => reminders.coming(events),
                Message::Calendar => reminders.changed(),
            }
        }
        let due = shared().state.take_due(now(), &offset);
        changed |= !due.is_empty();
        if changed {
            save();
        }
        for due in &due {
            ringing.announce(due, TWELVE.load(Ordering::Relaxed));
        }
        let next_reminder = reminders.tick(now(), TWELVE.load(Ordering::Relaxed));
        let busy = ringing.tick();
        if changed || !due.is_empty() {
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        let next = {
            let state = &shared().state;
            let alarms = state.alarms.iter().any(|alarm| alarm.on);
            // Looked at again now and then, because the zone can change.
            let look = alarms.then(|| now() + 300);
            [state.next_due(&offset), look, next_reminder]
        };
        clock.wait(next.into_iter().flatten().min(), busy);
    }
}

fn snooze_timer(due: Due) {
    let mut shared = shared();
    if shared.state.add_timer(&due.name, state::SNOOZE, now())
        && let Some(timer) = shared.state.timers.last_mut()
    {
        timer.alarm = due.alarm;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_comes_back_and_a_broken_file_stays() {
        let folder = std::env::temp_dir().join(format!("shellwiz-timers-{}", std::process::id()));
        let path = folder.join(FILE);
        let mut kept = State::default();
        assert!(kept.add_timer("Tea", 3, 100));
        assert!(kept.add_alarm("Up", 420, 31, 100, &|_| 0));
        kept.stopwatch.start_or_pause(5000);
        crate::learned::store(&path, &kept).unwrap();
        assert_eq!(read(&path), Some(kept));
        assert_eq!(read(&folder.join("none")), Some(State::default()));
        std::fs::write(&path, b"{").unwrap();
        assert_eq!(read(&path), None);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
