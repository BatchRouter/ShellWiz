//! The listener of an X session. It sleeps until the X server says that a key
//! or a button was pressed, or that another window is in use. What is typed
//! stays in the keeper of this thread.

use super::{
    a11y,
    keymap::{self, Keymap},
};
use crate::codes::{
    fill,
    keeper::{Keeper, stroke},
    rules,
    store::{Code, Saved},
};
use std::{
    os::fd::AsRawFd,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event,
        xinput::{self, ConnectionExt as _, XIEventMask},
        xkb::{self, ConnectionExt as _},
        xproto::{
            AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _,
            CreateWindowAux, EventMask, GrabMode, GrabStatus, Window, WindowClass,
        },
    },
    rust_connection::RustConnection,
};
use zbus::blocking::{Connection as Bus, MessageIterator};

/// How long the person gets to let go of Shift.
const LET_GO: Duration = Duration::from_secs(1);
/// And the owner of the clipboard to hand it over.
const CLIPBOARD_WAIT: Duration = Duration::from_millis(500);
const BACKSPACE: u32 = 0xff08;
const LEFT: u32 = 0xff51;

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        CLIPBOARD,
        UTF8_STRING,
        _NET_ACTIVE_WINDOW,
        _NET_WM_PID,
        WIZ_CODES_STOP,
        WIZ_CODES_LOCK,
        WIZ_CODES_TEXT,
    }
}

struct Shared {
    connection: RustConnection,
    root: Window,
    /// Ours, to be woken up and to get the clipboard.
    window: Window,
    atoms: Atoms,
    locked: AtomicBool,
}

impl Shared {
    fn wake(&self, message: u32) {
        let event = ClientMessageEvent::new(32, self.window, message, [0; 5]);
        let sent = self
            .connection
            .send_event(false, self.window, EventMask::NO_EVENT, event);
        if sent.is_err() || self.connection.flush().is_err() {
            crate::log("The listener for short codes cannot be reached.");
        }
    }
}

/// Listens until it is dropped.
pub struct Listener {
    shared: Arc<Shared>,
    /// Says when the screen locks.
    lock: Option<Bus>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        if let Some(bus) = self.lock.take()
            && bus.close().is_err()
        {
            crate::log("The watch for the screen lock did not close.");
        }
        self.shared.wake(self.shared.atoms.WIZ_CODES_STOP);
    }
}

impl Listener {
    pub fn start(saved: &Saved) -> Result<Self, String> {
        let shared =
            Arc::new(connect().map_err(|error| format!("Short codes cannot listen. {error}"))?);
        let lock = watch_lock(&shared);
        shared
            .locked
            .store(crate::clips::locked(), Ordering::Release);
        let mut hearing = Hearing::new(shared.clone(), saved.clone());
        thread::Builder::new()
            .name("shellwiz-codes".into())
            .spawn(move || hearing.listen())
            .map_err(|error| error.to_string())?;
        Ok(Self { shared, lock })
    }
}

fn connect() -> Result<Shared, Box<dyn std::error::Error>> {
    let (connection, screen) = RustConnection::connect(None)?;
    let root = connection.setup().roots[screen].root;
    connection.xinput_xi_query_version(2, 2)?.reply()?;
    connection.xkb_use_extension(1, 0)?.reply()?;
    // Raw events are only observed. They never take a key from an app.
    let mask = xinput::EventMask {
        deviceid: xinput::Device::ALL_MASTER.into(),
        mask: vec![
            XIEventMask::RAW_KEY_PRESS
                | XIEventMask::RAW_KEY_RELEASE
                | XIEventMask::RAW_BUTTON_PRESS
                | XIEventMask::RAW_TOUCH_BEGIN,
        ],
    };
    connection.xinput_xi_select_events(root, &[mask])?.check()?;
    let maps = xkb::MapPart::KEY_TYPES | xkb::MapPart::KEY_SYMS;
    let news = xkb::EventType::MAP_NOTIFY | xkb::EventType::NEW_KEYBOARD_NOTIFY;
    connection
        .xkb_select_events(
            keymap::CORE,
            xkb::EventType::from(0u16),
            news,
            maps,
            maps,
            &Default::default(),
        )?
        .check()?;
    let watch = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    connection.change_window_attributes(root, &watch)?.check()?;
    let window = connection.generate_id()?;
    connection
        .create_window(
            0,
            window,
            root,
            -1,
            -1,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new(),
        )?
        .check()?;
    let atoms = Atoms::new(&connection)?.reply()?;
    Ok(Shared {
        connection,
        root,
        window,
        atoms,
        locked: AtomicBool::new(false),
    })
}

/// The lock screen gets its password through the same keys.
fn watch_lock(shared: &Arc<Shared>) -> Option<Bus> {
    let bus = Bus::session().ok()?;
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .member("ActiveChanged")
        .ok()?
        .build();
    let signals = MessageIterator::for_match_rule(rule, &bus, None).ok()?;
    let shared = shared.clone();
    thread::Builder::new()
        .name("shellwiz-codes-lock".into())
        .spawn(move || {
            for signal in signals.flatten() {
                let header = signal.header();
                let saver = header
                    .interface()
                    .is_some_and(|name| name.ends_with("ScreenSaver"));
                if let Ok(on) = signal.body().deserialize::<bool>()
                    && saver
                {
                    shared.locked.store(on, Ordering::Release);
                    shared.wake(shared.atoms.WIZ_CODES_LOCK);
                }
            }
        })
        .ok()?;
    Some(bus)
}

/// The app of a window: its two names and its program.
struct App {
    instance: String,
    class: String,
    pid: u32,
}

impl App {
    /// Codes stay off in the apps of the list, in our own windows, which have
    /// a field of their own for trying, and where nothing says what app it is.
    fn refuses(&self, off: &[String]) -> bool {
        let names = [&self.instance, &self.class];
        let mut named = names.iter().filter(|name| !name.is_empty()).peekable();
        self.pid == std::process::id()
            || named.peek().is_none()
            || named.any(|name| rules::is_off(name, off) || name.eq_ignore_ascii_case("shellwiz"))
    }
}

#[derive(PartialEq)]
enum Heard {
    Nothing,
    /// A key that types, or a click.
    Input,
    Stop,
}

struct Hearing {
    shared: Arc<Shared>,
    saved: Saved,
    keeper: Keeper,
    map: Option<Keymap>,
    /// The keys that are down and hold a modifier.
    held: Vec<(u8, u16)>,
    active: Window,
    /// How long a key is held before it repeats.
    repeats: Duration,
    /// A code that the last key completed.
    complete: Option<usize>,
}

impl Hearing {
    fn new(shared: Arc<Shared>, saved: Saved) -> Self {
        let codes = saved.codes.iter().map(|one| one.code.as_str());
        let shared_connection = shared.clone();
        let keeper = Keeper::new(codes);
        let mut new = Self {
            shared,
            saved,
            keeper,
            map: None,
            held: Vec::new(),
            active: NONE,
            repeats: keymap::repeats_after(&shared_connection.connection),
            complete: None,
        };
        new.active = new.active_window();
        new.look_at_held();
        new
    }

    fn listen(&mut self) {
        loop {
            match self.shared.connection.poll_for_event() {
                Ok(Some(event)) => {
                    if self.hear(event) == Heard::Stop {
                        break;
                    }
                    if let Some(found) = self.complete.take()
                        && self.replace(found) == Heard::Stop
                    {
                        break;
                    }
                }
                Ok(None) => {
                    wait(&self.shared.connection, self.keeper.expires());
                    self.keeper.tick(Instant::now());
                }
                Err(error) => {
                    crate::log(&format!("Short codes stopped listening: {error}"));
                    break;
                }
            }
        }
        self.keeper.wipe();
    }

    fn hear(&mut self, event: Event) -> Heard {
        match event {
            Event::XinputRawKeyPress(key) => return self.key(key.detail as u8),
            Event::XinputRawKeyRelease(key) => {
                self.held.retain(|(code, _)| u32::from(*code) != key.detail);
                self.keeper
                    .release(key.detail, self.repeats, Instant::now());
            }
            Event::XinputRawButtonPress(_) | Event::XinputRawTouchBegin(_) => {
                self.keeper.wipe();
                return Heard::Input;
            }
            Event::PropertyNotify(change)
                if change.atom == self.shared.atoms._NET_ACTIVE_WINDOW =>
            {
                let active = self.active_window();
                if active != self.active {
                    self.active = active;
                    self.keeper.wipe();
                    // The person may have changed it in the window before.
                    self.repeats = keymap::repeats_after(&self.shared.connection);
                    return Heard::Input;
                }
            }
            Event::MappingNotify(_) | Event::XkbMapNotify(_) | Event::XkbNewKeyboardNotify(_) => {
                self.map = None;
            }
            Event::ClientMessage(message) if message.window == self.shared.window => {
                if message.type_ == self.shared.atoms.WIZ_CODES_STOP {
                    return Heard::Stop;
                }
                self.keeper.wipe();
            }
            _ => {}
        }
        Heard::Nothing
    }

    fn map(&mut self) -> Option<&Keymap> {
        if self.map.is_none() {
            self.map = Keymap::read(&self.shared.connection);
        }
        self.map.as_ref()
    }

    fn key(&mut self, code: u8) -> Heard {
        let Some(map) = self.map() else {
            self.keeper.wipe();
            return Heard::Input;
        };
        let holds = keymap::holds(map.symbol(code, 0, 0).0);
        if holds != 0 {
            self.held.push((code, holds));
            return Heard::Nothing;
        }
        if self.shared.locked.load(Ordering::Acquire) {
            self.keeper.wipe();
            return Heard::Input;
        }
        let state = self.shared.connection.xkb_get_state(keymap::CORE);
        let Some(state) = state.ok().and_then(|cookie| cookie.reply().ok()) else {
            self.keeper.wipe();
            return Heard::Input;
        };
        let held = self.held.iter().fold(0, |all, (_, bit)| all | bit);
        let mods = held | u16::from(state.locked_mods);
        let group = u8::from(state.group);
        let (symbol, locked) = self
            .map
            .as_ref()
            .map_or((0, false), |map| map.symbol(code, group, mods));
        let mut letter = xkeysym::Keysym::new(symbol).key_char();
        if !locked && mods & keymap::LOCK != 0 {
            letter = letter.and_then(|letter| letter.to_uppercase().next());
        }
        let chord = held & (keymap::CONTROL | keymap::ALT | keymap::SUPER) != 0;
        let stroke = stroke(symbol, letter, chord);
        self.complete = self
            .keeper
            .key(code.into(), stroke, self.repeats, Instant::now());
        Heard::Input
    }

    /// Looks up which keys are down, after some presses went by unheard.
    fn look_at_held(&mut self) {
        self.held.clear();
        let down = self.shared.connection.query_keymap();
        let Some(down) = down.ok().and_then(|cookie| cookie.reply().ok()) else {
            return;
        };
        let Some(map) = self.map() else { return };
        let keys =
            (8..=u8::MAX).filter(|code| down.keys[usize::from(code / 8)] & (1 << (code % 8)) != 0);
        self.held = keys
            .map(|code| (code, keymap::holds(map.symbol(code, 0, 0).0)))
            .filter(|(_, bit)| *bit != 0)
            .collect();
    }

    fn active_window(&self) -> Window {
        let shared = &self.shared;
        self.number(
            shared.root,
            shared.atoms._NET_ACTIVE_WINDOW,
            AtomEnum::WINDOW,
        )
    }

    fn number(&self, window: Window, property: u32, kind: AtomEnum) -> u32 {
        let reply = self
            .shared
            .connection
            .get_property(false, window, property, kind, 0, 1);
        let reply = reply.ok().and_then(|cookie| cookie.reply().ok());
        reply.and_then(|reply| reply.value32()?.next()).unwrap_or(0)
    }

    fn app(&self, window: Window) -> App {
        let reply = self.shared.connection.get_property(
            false,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            0,
            256,
        );
        let value = reply.ok().and_then(|cookie| cookie.reply().ok());
        let value = value.map(|reply| reply.value).unwrap_or_default();
        let mut parts = value
            .split(|byte| *byte == 0)
            .map(|part| String::from_utf8_lossy(part).into_owned());
        App {
            instance: parts.next().unwrap_or_default(),
            class: parts.next().unwrap_or_default(),
            pid: self.number(window, self.shared.atoms._NET_WM_PID, AtomEnum::CARDINAL),
        }
    }

    /// Takes the code back and types its text, when the window allows it.
    fn replace(&mut self, found: usize) -> Heard {
        let Some(code) = self.saved.codes.get(found).cloned() else {
            return Heard::Nothing;
        };
        let window = self.active;
        let app = self.app(window);
        if window == NONE || app.refuses(&self.saved.off) || a11y::password(app.pid) == Some(true) {
            return Heard::Nothing;
        }
        let clipboard = match fill::needs_clipboard(&code.text) {
            true => self.clipboard(),
            false => Ok(String::new()),
        };
        let clipboard = match clipboard {
            Ok(text) => text,
            Err(heard) => return heard,
        };
        match self.settle() {
            Heard::Nothing => {}
            heard => return heard,
        }
        if self.shared.locked.load(Ordering::Acquire) || self.active != window {
            return Heard::Nothing;
        }
        if self.keyboard_taken() {
            return Heard::Nothing;
        }
        if self.type_out(&code, &clipboard).is_err() {
            // An error of the X server can hold parts of what was to be typed.
            crate::log("A short code could not be typed.");
        }
        let heard = self.after_typing();
        self.keeper.wipe();
        self.look_at_held();
        heard
    }

    /// Whether another program holds the keyboard, as a lock screen, a
    /// password window or a menu does. What is typed then goes there, and not
    /// to the window in use. Taking it for a moment is the way to ask.
    fn keyboard_taken(&self) -> bool {
        let connection = &self.shared.connection;
        let (now, mode) = (CURRENT_TIME, GrabMode::ASYNC);
        let asked = connection.grab_keyboard(false, self.shared.root, now, mode, mode);
        let got = asked.ok().and_then(|cookie| cookie.reply().ok());
        if got.is_none_or(|reply| reply.status != GrabStatus::SUCCESS) {
            return true;
        }
        let back = connection.ungrab_keyboard(now);
        back.is_err() || connection.flush().is_err()
    }

    /// Waits until Shift and other such keys are let go, so that they do not
    /// change what is typed. Anything else that is done meanwhile gives the
    /// replacing up.
    fn settle(&mut self) -> Heard {
        let until = Instant::now() + LET_GO;
        loop {
            match self.shared.connection.poll_for_event() {
                Ok(Some(event)) => match self.hear(event) {
                    Heard::Nothing => {}
                    heard => {
                        self.complete = None;
                        return heard;
                    }
                },
                Ok(None) => {
                    if self.held.is_empty() {
                        return Heard::Nothing;
                    }
                    if Instant::now() >= until {
                        return Heard::Input;
                    }
                    wait(&self.shared.connection, Some(until));
                }
                Err(_) => return Heard::Stop,
            }
        }
    }

    fn clipboard(&mut self) -> Result<String, Heard> {
        let shared = self.shared.clone();
        let (connection, atoms) = (&shared.connection, shared.atoms);
        let asked = connection.convert_selection(
            shared.window,
            atoms.CLIPBOARD,
            atoms.UTF8_STRING,
            atoms.WIZ_CODES_TEXT,
            CURRENT_TIME,
        );
        if asked.is_err() || connection.flush().is_err() {
            return Ok(String::new());
        }
        let until = Instant::now() + CLIPBOARD_WAIT;
        while Instant::now() < until {
            match connection.poll_for_event() {
                Ok(Some(Event::SelectionNotify(answer))) if answer.requestor == shared.window => {
                    if answer.property == NONE {
                        break;
                    }
                    let text = connection.get_property(
                        true,
                        shared.window,
                        answer.property,
                        atoms.UTF8_STRING,
                        0,
                        fill::LONGEST as u32,
                    );
                    let text = text.ok().and_then(|cookie| cookie.reply().ok());
                    let text = text.map(|reply| reply.value).unwrap_or_default();
                    return Ok(String::from_utf8_lossy(&text).into_owned());
                }
                Ok(Some(event)) => match self.hear(event) {
                    Heard::Nothing => {}
                    heard => return Err(heard),
                },
                Ok(None) => wait(connection, Some(until)),
                Err(_) => return Err(Heard::Stop),
            }
        }
        Ok(String::new())
    }

    fn type_out(&mut self, code: &Code, clipboard: &str) -> Result<(), String> {
        let map = self.map().ok_or("the keys are unknown")?;
        let (back, left) = (map.code(BACKSPACE), map.code(LEFT));
        let (Some(back), Some(left)) = (back, left) else {
            return Err("the keyboard has no Backspace or arrow".into());
        };
        let with = fill::With {
            now: super::local_now(),
            clipboard,
        };
        let (text, after) = fill::fill(&code.text, &with);
        crate::emoji::type_over(back, code.code.chars().count(), &text, left, after)
    }

    /// Our own typing comes back as events, which must not be read as typed.
    fn after_typing(&mut self) -> Heard {
        let synced = self.shared.connection.get_input_focus();
        if synced.ok().and_then(|cookie| cookie.reply().ok()).is_none() {
            return Heard::Stop;
        }
        let mut heard = Heard::Nothing;
        while let Ok(Some(event)) = self.shared.connection.poll_for_event() {
            match event {
                Event::XinputRawKeyPress(_) | Event::XinputRawKeyRelease(_) => {}
                event => {
                    if self.hear(event) == Heard::Stop {
                        heard = Heard::Stop;
                    }
                }
            }
        }
        heard
    }
}

/// Sleeps until the X server says something, not longer than until then.
fn wait(connection: &RustConnection, until: Option<Instant>) {
    let left = until.map_or(-1, |until| {
        let left = until.saturating_duration_since(Instant::now());
        left.as_millis() as i32 + 1
    });
    let mut waits = libc::pollfd {
        fd: connection.stream().as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: the one entry is ours, and its file is open for this call.
    unsafe { libc::poll(&mut waits, 1, left) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_of_the_list_and_our_own_windows_are_refused() {
        let off = vec!["foot".to_owned(), "gnome-terminal".to_owned()];
        let app = |instance: &str, class: &str, pid| App {
            instance: instance.into(),
            class: class.into(),
            pid,
        };
        assert!(app("gnome-terminal-server", "Gnome-terminal", 1).refuses(&off));
        assert!(app("foot", "foot", 1).refuses(&off));
        assert!(app("", "", 1).refuses(&off));
        assert!(app("shellwiz", "shellwiz", 1).refuses(&off));
        assert!(app("gedit", "Gedit", std::process::id()).refuses(&off));
        assert!(!app("gedit", "Gedit", 1).refuses(&off));
    }
}
