//! Short codes in our own session. The keys pass through here, so the codes are
//! matched and replaced here, and the shell never hears what was typed.

#[path = "../../src/codes/fill.rs"]
pub mod fill;
#[path = "../../src/codes/keeper.rs"]
pub mod keeper;
#[path = "../../src/codes/rules.rs"]
#[allow(dead_code)] // The shell uses the rest.
pub mod rules;

use std::{
    io::{PipeReader, Read},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use keeper::{Keeper, Stroke, stroke};
use smithay::{
    backend::input::KeyState,
    input::keyboard::{FilterResult, Keycode, xkb},
    reexports::{
        calloop::{
            RegistrationToken,
            channel::{self, Sender},
            timer::{TimeoutAction, Timer},
        },
        rustix::{
            event::{PollFd, PollFlags, Timespec, poll},
            io::Errno,
        },
        wayland_server::protocol::wl_surface::WlSurface,
    },
    utils::{Clock, Monotonic, SERIAL_COUNTER},
    wayland::{seat::WaylandFocus, selection::data_device::request_data_device_client_selection},
};

use crate::{handlers::Focus, state::State};

/// Left, as keys are numbered here.
const LEFT: u32 = 113;
const TEXT: &str = "text/plain;charset=utf-8";
/// How long a complete code waits for the app, Shift and the clipboard.
const LET_GO: Duration = Duration::from_secs(1);

#[derive(Default)]
pub struct Codes {
    keeper: Keeper,
    codes: Vec<(String, String)>,
    off: Vec<String>,
    offset: i64,
    /// The program that told of them.
    owner: u32,
    /// Forgets what was typed when nothing follows.
    timer: Option<RegistrationToken>,
    pending: Option<Pending>,
    /// Which pending code the clipboard is read for.
    asked: u64,
    clipboard: Option<Sender<(u64, String)>>,
}

/// A code that is complete and waits for what it needs.
struct Pending {
    code: usize,
    surface: WlSurface,
    /// The app says that the code is right before the cursor. Its last key may
    /// still be on its way there, and text would go past it.
    there: bool,
    /// `None` while it is read.
    clipboard: Option<String>,
    since: Instant,
}

impl Codes {
    pub fn set(&mut self, owner: u32, codes: Vec<(String, String)>, off: Vec<String>, offset: i64) {
        self.wipe();
        self.keeper = Keeper::new(codes.iter().map(|(code, _)| code.as_str()));
        (self.owner, self.codes, self.off, self.offset) = (owner, codes, off, offset);
    }

    /// The program is gone, and its codes with it.
    pub fn forget(&mut self, owner: u32) {
        if self.owner == owner {
            self.set(0, Vec::new(), Vec::new(), 0);
        }
    }

    pub fn wipe(&mut self) {
        self.keeper.wipe();
        self.pending = None;
    }

    /// The code that waits until the app has it.
    pub fn waits_for(&self) -> Option<&str> {
        let pending = self.pending.as_ref()?;
        self.codes.get(pending.code).map(|(code, _)| code.as_str())
    }
}

impl State {
    /// Looks at a key after it has gone to the app. `typed` is its symbol and
    /// whether Ctrl, Alt or Super was held, and `taken` that no app got it.
    pub fn codes_key(&mut self, key: u32, typed: Option<(u32, bool)>, taken: bool, pressed: bool) {
        if self.codes.codes.is_empty() {
            return;
        }
        if self.locked.is_some() || (taken && pressed) {
            self.codes.wipe();
            return;
        }
        let Some((symbol, chord)) = typed.filter(|_| pressed) else {
            let repeats = self.devices.repeats_after();
            self.codes.keeper.release(key, repeats, Instant::now());
            // Shift may have been let go.
            self.type_code();
            return;
        };
        let letter = char::from_u32(xkb::keysym_to_utf32(symbol.into()));
        let stroke = stroke(symbol, letter.filter(|one| *one != '\0'), chord);
        if stroke != Stroke::Nothing {
            // Something else was typed before the last code was replaced.
            self.codes.pending = None;
        }
        let repeats = self.devices.repeats_after();
        let found = self.codes.keeper.key(key, stroke, repeats, Instant::now());
        if let Some(found) = found {
            self.complete_code(found);
        }
        self.watch_codes();
    }

    fn watch_codes(&mut self) {
        if self.codes.timer.is_some() {
            return;
        }
        let Some(end) = self.codes.keeper.expires() else {
            return;
        };
        let timer = Timer::from_deadline(end);
        let added = self.handle.insert_source(timer, |_, _, state| {
            state.codes.keeper.tick(Instant::now());
            match state.codes.keeper.expires() {
                Some(end) => TimeoutAction::ToInstant(end),
                None => {
                    state.codes.timer = None;
                    TimeoutAction::Drop
                }
            }
        });
        self.codes.timer = added.ok();
        if self.codes.timer.is_none() {
            // Better nothing kept than kept for ever.
            self.codes.keeper.wipe();
        }
    }

    /// The surface with the keyboard, when codes may be replaced there: an app
    /// that is not on the list, with a field that takes text and is not secret.
    fn code_field(&self) -> Option<WlSurface> {
        let Some(Focus::Window(window)) = &self.focus else {
            return None;
        };
        let managed = &self.windows[self.find(window)?];
        let app = managed.names().1;
        if managed.pid == self.codes.owner
            || app.eq_ignore_ascii_case("shellwiz")
            || rules::is_off(&app, &self.codes.off)
        {
            return None;
        }
        let surface = window.wl_surface()?.into_owned();
        (self.protocols.text.secret(&surface) == Some(false)).then_some(surface)
    }

    fn complete_code(&mut self, found: usize) {
        let Some((_, text)) = self.codes.codes.get(found) else {
            return;
        };
        let needs = fill::needs_clipboard(text);
        let Some(surface) = self.code_field() else {
            return;
        };
        self.codes.pending = Some(Pending {
            code: found,
            surface,
            there: false,
            clipboard: (!needs).then(String::new),
            since: Instant::now(),
        });
        if needs {
            self.ask_clipboard();
        }
        self.type_code();
    }

    fn ask_clipboard(&mut self) {
        self.codes.asked += 1;
        let asked = self.codes.asked;
        let sent = self.clipboard_sender().and_then(|sender| {
            let (reader, writer) = std::io::pipe().ok()?;
            let writer = writer.into();
            request_data_device_client_selection::<State>(&self.seat, TEXT.into(), writer).ok()?;
            std::thread::Builder::new()
                .name("codes-clipboard".into())
                .spawn(move || {
                    let text = read_in_time(reader, 4 * fill::LONGEST, LET_GO);
                    let _ = sender.send((asked, String::from_utf8_lossy(&text).into_owned()));
                })
                .ok()
        });
        if sent.is_none()
            && let Some(pending) = &mut self.codes.pending
        {
            pending.clipboard = Some(String::new());
        }
    }

    fn clipboard_sender(&mut self) -> Option<Sender<(u64, String)>> {
        if self.codes.clipboard.is_none() {
            let (sender, heard) = channel::channel();
            let added = self.handle.insert_source(heard, |event, _, state| {
                if let channel::Event::Msg((asked, text)) = event
                    && asked == state.codes.asked
                    && let Some(pending) = &mut state.codes.pending
                {
                    pending.clipboard = Some(text);
                    state.type_code();
                }
            });
            self.codes.clipboard = added.ok().map(|_| sender);
        }
        self.codes.clipboard.clone()
    }

    /// The app told whether the code is before the cursor.
    pub fn code_there(&mut self, there: bool) {
        if let Some(pending) = &mut self.codes.pending {
            pending.there = there;
            self.type_code();
        }
    }

    /// Puts the text in the place of the code, once nothing is missing.
    fn type_code(&mut self) {
        let ready = self.codes.pending.as_ref();
        let held = self.held();
        let modified = held.shift || held.ctrl || held.alt || held.logo || held.iso_level3_shift;
        if ready.is_none_or(|pending| !pending.there || pending.clipboard.is_none()) || modified {
            return;
        }
        let Some(pending) = self.codes.pending.take() else {
            return;
        };
        if pending.since.elapsed() > LET_GO
            || self.locked.is_some()
            || self.code_field().as_ref() != Some(&pending.surface)
        {
            return;
        }
        let Some((code, text)) = self.codes.codes.get(pending.code) else {
            return;
        };
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let with = fill::With {
            now: now.map_or(0, |since| since.as_secs() as i64) + self.codes.offset,
            clipboard: pending.clipboard.as_deref().unwrap_or_default(),
        };
        let back = code.len();
        let (text, after) = fill::fill(text, &with);
        self.protocols.text.replace(&pending.surface, back, &text);
        self.press(LEFT, after);
    }

    /// Presses a key for the app that has the keyboard.
    fn press(&mut self, code: u32, times: usize) {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return;
        };
        let time = Clock::<Monotonic>::new().now().as_millis();
        for _ in 0..times {
            for state in [KeyState::Pressed, KeyState::Released] {
                let serial = SERIAL_COUNTER.next_serial();
                keyboard.input::<(), _>(
                    self,
                    Keycode::new(code),
                    state,
                    serial,
                    time,
                    |_, _, _| FilterResult::Forward,
                );
            }
        }
    }
}

/// Reads what an app sends, up to `most` bytes. An app that does not finish in
/// time gives nothing, so that no thread waits for it for ever.
fn read_in_time(mut from: PipeReader, most: usize, patience: Duration) -> Vec<u8> {
    let until = Instant::now() + patience;
    let mut all = Vec::new();
    let mut part = [0; 4096];
    while all.len() < most {
        let left = until.saturating_duration_since(Instant::now());
        let left = Timespec {
            tv_sec: left.as_secs() as i64,
            tv_nsec: left.subsec_nanos().into(),
        };
        let mut ready = [PollFd::new(&from, PollFlags::IN)];
        match poll(&mut ready, Some(&left)) {
            Ok(1..) => {}
            Err(Errno::INTR) => continue,
            _ => return Vec::new(),
        }
        match from.read(&mut part) {
            Ok(0) => break,
            Ok(length) => all.extend_from_slice(&part[..length]),
            Err(_) => return Vec::new(),
        }
    }
    all.truncate(most);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn an_app_that_does_not_finish_gives_nothing() {
        let soon = Duration::from_millis(50);
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(b"half").unwrap();
        assert!(read_in_time(reader, 100, soon).is_empty());
        let (reader, mut writer) = std::io::pipe().unwrap();
        writer.write_all(b"all of it").unwrap();
        drop(writer);
        assert_eq!(read_in_time(reader, 6, soon), b"all of");
    }

    fn codes() -> Codes {
        let mut codes = Codes::default();
        codes.set(7, vec![(";a".into(), "text".into())], Vec::new(), 3600);
        codes
    }

    #[test]
    fn the_codes_go_with_the_program_that_told_of_them() {
        let mut one = codes();
        one.forget(8);
        assert_eq!(one.codes.len(), 1);
        one.forget(7);
        assert!(one.codes.is_empty() && one.owner == 0);
    }

    #[test]
    fn wiping_drops_what_was_typed() {
        let mut one = codes();
        one.keeper.press(Stroke::Char(';'), Instant::now());
        one.wipe();
        assert!(one.keeper.empty());
        assert_eq!(one.keeper.press(Stroke::Char('a'), Instant::now()), None);
    }
}
