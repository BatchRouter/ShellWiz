//! Locks the screen, and turns it dark when nobody is there.
//!
//! The lock screen is a program of its own. For as long as the screen is
//! locked, it is started again whenever it ends, and nothing else is shown.

use std::{
    ffi::OsString,
    process::ExitStatus,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use smithay::reexports::calloop::{
    RegistrationToken,
    channel::{self, Sender},
    timer::{TimeoutAction, Timer},
};

use crate::{messages::News, protocols::Locked, state::State};

const PROGRAM: &str = "wiz-lock";
/// Before a lock screen that broke is started again.
const AGAIN: Duration = Duration::from_secs(1);
/// A locked screen does not have to stay on for longer.
const LOCKED: Duration = Duration::from_secs(30);

pub struct Keeper {
    /// The lock screen runs.
    running: bool,
    /// The number of that program, or 0. No other program may lock or unlock.
    pub program: Arc<AtomicU32>,
    ended: Option<Sender<Option<ExitStatus>>>,
    pub dark: bool,
    limits: Limits,
    /// When a key, the mouse or a finger did something.
    last: Instant,
    timer: Option<RegistrationToken>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Limits {
    /// So long without anybody, and the screen turns dark.
    dark: Option<Duration>,
    /// So long after that, and it is locked.
    lock: Option<Duration>,
}

#[derive(Debug, PartialEq, Eq)]
enum Next {
    TurnDark,
    Lock,
    /// Look again after this time.
    Wait(Duration),
    /// Nothing happens until somebody comes back.
    Rest,
}

impl Limits {
    fn next(self, away: Duration, dark: bool, locked: bool) -> Next {
        let Some(mut until) = self.dark else {
            return Next::Rest;
        };
        if locked {
            until = until.min(LOCKED);
        }
        if !dark {
            return match until.saturating_sub(away) {
                Duration::ZERO => Next::TurnDark,
                left => Next::Wait(left),
            };
        }
        match self.lock {
            Some(lock) if !locked => match (until + lock).saturating_sub(away) {
                Duration::ZERO => Next::Lock,
                left => Next::Wait(left),
            },
            _ => Next::Rest,
        }
    }
}

impl Default for Keeper {
    fn default() -> Self {
        Self {
            running: false,
            program: Arc::default(),
            ended: None,
            dark: false,
            limits: Limits::default(),
            last: Instant::now(),
            timer: None,
        }
    }
}

impl State {
    /// Locks the screen. Everyone hears of it once all apps are out of sight.
    pub fn lock_screen(&mut self) {
        self.codes.wipe();
        if self.locked.as_ref().is_some_and(Locked::hidden) {
            self.tell_locked();
        }
        if !self.keeper.running {
            self.run_lock();
        }
    }

    fn run_lock(&mut self) {
        let own = std::env::current_exe().ok();
        let beside = own.map(|own| own.with_file_name(PROGRAM));
        let name = beside
            .filter(|program| program.exists())
            .map_or_else(|| OsString::from(PROGRAM), OsString::from);
        let Some(ended) = self.lock_ends() else {
            return self.tell_locked();
        };
        match self.program(&name, None).spawn() {
            Ok(mut child) => {
                self.keeper.running = true;
                self.keeper.program.store(child.id(), Ordering::Release);
                thread::spawn(move || {
                    let _ = ended.send(child.wait().ok());
                });
            }
            Err(error) => {
                eprintln!("The lock screen does not start: {error}");
                self.lock_later();
                self.tell_locked();
            }
        }
    }

    /// Where the end of the lock screen is told.
    fn lock_ends(&mut self) -> Option<Sender<Option<ExitStatus>>> {
        if self.keeper.ended.is_none() {
            let (ended, ends) = channel::channel();
            let added = self.handle.insert_source(ends, |event, _, state| {
                if let channel::Event::Msg(status) = event {
                    state.lock_ended(status);
                }
            });
            match added {
                Ok(_) => self.keeper.ended = Some(ended),
                Err(error) => eprintln!("Nobody would look after the lock screen: {error}"),
            }
        }
        self.keeper.ended.clone()
    }

    fn lock_ended(&mut self, status: Option<ExitStatus>) {
        self.keeper.running = false;
        self.keeper.program.store(0, Ordering::Release);
        if self.locked.is_some() {
            eprintln!("The lock screen broke ({status:?}). The screen stays locked.");
            self.dirty = true;
            self.lock_later();
        } else {
            self.tell_locked();
        }
    }

    /// Tries once more, for as long as the screen is locked.
    fn lock_later(&mut self) {
        if self.locked.is_none() {
            return;
        }
        let timer = Timer::from_duration(AGAIN);
        let added = self.handle.insert_source(timer, |_, _, state| {
            if state.locked.is_some() && !state.keeper.running {
                state.run_lock();
            }
            TimeoutAction::Drop
        });
        if let Err(error) = added {
            eprintln!("The lock screen does not come back: {error}");
        }
    }

    pub fn tell_locked(&mut self) {
        let on = self.locked.as_ref().is_some_and(Locked::hidden);
        self.tell_everyone(&News::Locked { on });
        self.may_sleep();
    }

    /// Both are in seconds. Without the first one, the second one never starts.
    pub fn set_idle(&mut self, dark: Option<u32>, lock: Option<u32>) {
        let limit = |seconds: u32| Duration::from_secs(seconds.into());
        let limits = Limits {
            dark: dark.filter(|seconds| *seconds > 0).map(limit),
            lock: lock.map(limit),
        };
        if self.keeper.limits != limits {
            self.keeper.limits = limits;
            self.watch_idle();
        }
    }

    /// Something was pressed or moved, so nobody is away. True when that only
    /// brought back the light.
    pub fn stay_awake(&mut self) -> bool {
        let seat = self.seat.clone();
        self.protocols.idle.notify_activity(&seat);
        self.keeper.last = Instant::now();
        let woke = std::mem::take(&mut self.keeper.dark);
        if woke {
            self.dirty = true;
        }
        if woke || self.keeper.timer.is_none() {
            self.watch_idle();
        }
        woke
    }

    /// Waits for the moment when the next thing has to happen.
    fn watch_idle(&mut self) {
        if let Some(timer) = self.keeper.timer.take() {
            self.handle.remove(timer);
        }
        if self.keeper.limits.dark.is_none() {
            return;
        }
        let added = self
            .handle
            .insert_source(Timer::immediate(), |_, _, state| state.idle_step());
        match added {
            Ok(timer) => self.keeper.timer = Some(timer),
            Err(error) => eprintln!("The screen stays on: {error}"),
        }
    }

    fn idle_step(&mut self) -> TimeoutAction {
        if self.protocols.kept_awake {
            // A film runs. The time counts from its end.
            self.keeper.last = Instant::now();
        }
        let away = self.keeper.last.elapsed();
        let Keeper { limits, dark, .. } = self.keeper;
        match limits.next(away, dark, self.locked.is_some()) {
            Next::Wait(time) => return TimeoutAction::ToDuration(time),
            Next::TurnDark => {
                self.keeper.dark = true;
                self.dirty = true;
            }
            Next::Lock => self.lock_screen(),
            Next::Rest => {
                self.keeper.timer = None;
                return TimeoutAction::Drop;
            }
        }
        // What comes after this is found out in a moment.
        TimeoutAction::ToDuration(AGAIN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn it_gets_dark_first_and_is_locked_later() {
        let limits = Limits {
            dark: Some(seconds(300)),
            lock: Some(seconds(60)),
        };
        let next = |away, dark, locked| limits.next(seconds(away), dark, locked);
        assert_eq!(next(0, false, false), Next::Wait(seconds(300)));
        assert_eq!(next(299, false, false), Next::Wait(seconds(1)));
        assert_eq!(next(300, false, false), Next::TurnDark);
        assert_eq!(next(310, true, false), Next::Wait(seconds(50)));
        assert_eq!(next(360, true, false), Next::Lock);
        assert_eq!(next(400, true, true), Next::Rest);
    }

    #[test]
    fn a_locked_screen_gets_dark_sooner() {
        let limits = Limits {
            dark: Some(seconds(300)),
            lock: None,
        };
        assert_eq!(limits.next(seconds(30), false, true), Next::TurnDark);
        assert_eq!(limits.next(seconds(999), true, false), Next::Rest);
    }

    #[test]
    fn without_a_limit_nothing_happens() {
        let away = seconds(1_000_000);
        assert_eq!(Limits::default().next(away, false, false), Next::Rest);
        assert_eq!(Limits::default().next(away, true, true), Next::Rest);
    }
}
