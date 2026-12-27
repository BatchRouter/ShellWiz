//! Global shortcuts through X11 key grabs. On Wayland the window manager has
//! the shortcuts and starts `shellwiz --toggle` and similar commands.
use crate::wm::ours::{self, Ask, Key};
use shellwiz::keywiz::Shortcut;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xinput::{self, ConnectionExt as _, XIEventMask},
        xproto::{ConnectionExt as _, GrabMode, Keycode, ModMask, Window},
    },
    rust_connection::RustConnection,
};

const SUPER: [u32; 2] = [0xffeb, 0xffec];
/// Longer presses are not a tap.
const TAP: Duration = Duration::from_millis(700);
/// The keys 1 to 9 and 0, which with Super start the apps of the bar.
const NUMBERS: [u32; 10] = [0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x30];
const SUPER_HELD: u16 = 1 << 6;
/// Super is held this long before the apps show their numbers.
const SHOW_AFTER: Duration = Duration::from_millis(400);
/// Caps Lock and Num Lock must not disable a shortcut.
const LOCKS: [u16; 4] = [0, 1 << 1, 1 << 4, 1 << 1 | 1 << 4];

struct Grab {
    id: i32,
    key: Keycode,
    modifiers: u16,
}

struct Shared {
    connection: RustConnection,
    root: Window,
    grabs: Mutex<Vec<Grab>>,
    /// The number keys that are ours, each with its place on the bar.
    numbers: Mutex<Vec<(Keycode, usize)>>,
    /// Which press of Super is waiting to show the numbers.
    holding: Mutex<Hold>,
    /// The keyboard layout changed and key codes may have moved.
    outdated: AtomicBool,
}

pub struct Hotkeys(Option<Arc<Shared>>, Vec<Key>);

impl Hotkeys {
    pub fn new(window: isize) -> Self {
        if ours::get().is_some() {
            let _ = ours::PRESSED.set(|id| {
                match id {
                    Some(id) if id < 0 => crate::bar_keys::ask((-1 - id) as usize),
                    Some(id) if crate::session_keys::pressed(id) => return,
                    Some(id) if !super::accept(id as usize) => return,
                    Some(_) => {}
                    None => super::request(shellwiz::keywiz::Action::Start),
                }
                crate::native::wake();
            });
            return Self(None, Vec::new());
        }
        // No X11 window means that this taskbar runs on Wayland.
        let shared = (window != 0).then(connect).and_then(|result| {
            result
                .inspect_err(|error| crate::log(&format!("Shortcuts are unavailable: {error}")))
                .ok()
        });
        if let Some(shared) = shared.clone() {
            std::thread::spawn(move || listen(&shared));
        }
        Self(shared, Vec::new())
    }

    pub fn clear(&mut self) {
        self.1.clear();
        self.tell();
        let Some(shared) = &self.0 else { return };
        for grab in shared.grabs.lock().unwrap().drain(..) {
            shared.release(grab.key, grab.modifiers);
        }
        shared.outdated.store(false, Ordering::Release);
        let _ = shared.connection.flush();
    }

    pub fn register(&mut self, id: i32, shortcut: Shortcut) -> bool {
        if ours::get().is_some() {
            let Some(symbol) = keysym(shortcut.key) else {
                return false;
            };
            let Shortcut {
                shift, ctrl, alt, ..
            } = shortcut;
            self.1.push(Key {
                id,
                symbol,
                shift,
                ctrl,
                alt,
                logo: false,
            });
            return self.tell();
        }
        // Another Wayland window manager owns the shortcuts, so none is missing.
        let Some(shared) = &self.0 else { return true };
        let modifiers = [
            (shortcut.shift, 1),
            (shortcut.ctrl, 1 << 2),
            (shortcut.alt, 1 << 3),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .fold(0, |all, (_, bit)| all | bit);
        let Some(key) = keysym(shortcut.key).and_then(|symbol| shared.keycode(symbol)) else {
            return false;
        };
        if !shared.take(key, modifiers) {
            return false;
        }
        shared
            .grabs
            .lock()
            .unwrap()
            .push(Grab { id, key, modifiers });
        true
    }

    /// Names all shortcuts to our own window manager.
    fn tell(&self) -> bool {
        let mut keys = self.1.clone();
        // Super with a number. Their own numbers are below zero.
        keys.extend(NUMBERS.into_iter().zip(1..).map(|(symbol, place)| Key {
            id: -place,
            symbol,
            shift: false,
            ctrl: false,
            alt: false,
            logo: true,
        }));
        ours::get().is_some_and(|ours| ours.ask(&Ask::Keys { keys }).is_ok())
    }

    pub fn outdated(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|shared| shared.outdated.load(Ordering::Acquire))
    }
}

fn connect() -> Result<Arc<Shared>, String> {
    let text = |error: &dyn std::fmt::Display| format!("X11: {error}");
    let (connection, screen) = x11rb::connect(None).map_err(|e| text(&e))?;
    let root = connection.setup().roots[screen].root;
    // Raw events are only observed. They never take a key from an app.
    connection
        .xinput_xi_query_version(2, 2)
        .map_err(|e| text(&e))?
        .reply()
        .map_err(|e| text(&e))?;
    let mask = xinput::EventMask {
        deviceid: xinput::Device::ALL_MASTER.into(),
        mask: vec![
            XIEventMask::RAW_KEY_PRESS
                | XIEventMask::RAW_KEY_RELEASE
                | XIEventMask::RAW_BUTTON_PRESS,
        ],
    };
    connection
        .xinput_xi_select_events(root, &[mask])
        .map_err(|e| text(&e))?
        .check()
        .map_err(|e| text(&e))?;
    Ok(Arc::new(Shared {
        connection,
        root,
        grabs: Mutex::default(),
        numbers: Mutex::default(),
        holding: Mutex::default(),
        outdated: AtomicBool::new(false),
    }))
}

impl Shared {
    fn keycode(&self, symbol: u32) -> Option<Keycode> {
        let setup = self.connection.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = self
            .connection
            .get_keyboard_mapping(first, last - first + 1)
            .ok()?
            .reply()
            .ok()?;
        find_keycode(
            first,
            usize::from(map.keysyms_per_keycode),
            &map.keysyms,
            symbol,
        )
    }

    fn grab(&self, key: Keycode, modifiers: ModMask) -> bool {
        self.connection
            .grab_key(
                false,
                self.root,
                modifiers,
                key,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
            .is_ok_and(|cookie| cookie.check().is_ok())
    }

    fn take(&self, key: Keycode, modifiers: u16) -> bool {
        let taken = LOCKS
            .iter()
            .all(|locks| self.grab(key, (modifiers | locks).into()));
        if !taken {
            self.release(key, modifiers);
        }
        taken
    }

    fn release(&self, key: Keycode, modifiers: u16) {
        for locks in LOCKS {
            let _ = self
                .connection
                .ungrab_key(key, self.root, (modifiers | locks).into());
        }
    }

    /// Takes Super and the numbers. One that the desktop or another program
    /// already has stays theirs.
    fn take_numbers(&self) {
        let mut ours = self.numbers.lock().unwrap();
        for (key, _) in ours.drain(..) {
            self.release(key, SUPER_HELD);
        }
        for (place, symbol) in NUMBERS.into_iter().enumerate() {
            if let Some(key) = self.keycode(symbol)
                && !self.desktop_has(key)
                && self.take(key, SUPER_HELD)
            {
                ours.push((key, place));
            }
        }
        let places = ours.iter().fold(0, |all, &(_, place)| all | 1 << place);
        crate::bar_keys::take_over(places);
        let _ = self.connection.flush();
    }

    /// Desktops grab through XInput, which a plain grab does not collide with,
    /// so this asks the same way and lets go at once.
    fn desktop_has(&self, key: Keycode) -> bool {
        let modifiers = LOCKS.map(|locks| u32::from(SUPER_HELD | locks));
        let every: u16 = xinput::Device::ALL_MASTER.into();
        let grabbed = self
            .connection
            .xinput_xi_passive_grab_device(
                x11rb::CURRENT_TIME,
                self.root,
                x11rb::NONE,
                key.into(),
                every,
                xinput::GrabType::KEYCODE,
                xinput::GrabMode22::ASYNC,
                GrabMode::ASYNC,
                xinput::GrabOwner::NO_OWNER,
                &[u32::from(XIEventMask::KEY_PRESS)],
                &modifiers,
            )
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        let _ = self.connection.xinput_xi_passive_ungrab_device(
            self.root,
            key.into(),
            every,
            xinput::GrabType::KEYCODE,
            &modifiers,
        );
        // Without an answer nothing is taken by force.
        grabbed.is_none_or(|reply| !reply.modifiers.is_empty())
    }

    /// Whether another program, such as the desktop's own menu, holds a key.
    fn taken_elsewhere(&self, key: Keycode) -> bool {
        if !self.grab(key, ModMask::ANY) {
            return true;
        }
        let _ = self.connection.ungrab_key(key, self.root, ModMask::ANY);
        let _ = self.connection.flush();
        false
    }
}

fn listen(shared: &Arc<Shared>) {
    shared.take_numbers();
    let mut keys = SUPER.map(|symbol| shared.keycode(symbol));
    let mut tap = Tap::default();
    let mut repeat = Repeat::default();
    while let Ok(event) = shared.connection.wait_for_event() {
        match event {
            Event::KeyPress(event) => {
                if repeat.is_repeat(event.detail, event.time) {
                    continue;
                }
                let used = u16::from(event.state) & (1 | 1 << 2 | 1 << 3 | SUPER_HELD);
                let number = shared
                    .numbers
                    .lock()
                    .unwrap()
                    .iter()
                    .find_map(|&(key, place)| {
                        (key == event.detail && used == SUPER_HELD).then_some(place)
                    });
                if let Some(place) = number {
                    crate::bar_keys::ask(place);
                    crate::native::wake();
                    continue;
                }
                let id = shared
                    .grabs
                    .lock()
                    .unwrap()
                    .iter()
                    .find(|grab| grab.key == event.detail && grab.modifiers == used)
                    .map(|grab| grab.id);
                if let Some(id) = id
                    && super::accept(id as usize)
                {
                    crate::native::wake();
                }
            }
            Event::KeyRelease(event) => repeat.released(event.detail, event.time),
            Event::XinputRawKeyPress(event) => {
                let key = event.detail as Keycode;
                tap.pressed(key, keys.contains(&Some(key)), event.time);
                if keys.contains(&Some(key)) {
                    wait_for_numbers(shared, key);
                }
            }
            Event::XinputRawKeyRelease(event) => {
                let key = event.detail as Keycode;
                if shared.holding.lock().unwrap().released(key) && crate::bar_keys::show(false) {
                    crate::native::wake();
                }
                if tap.released(key, event.time) && !shared.taken_elsewhere(key) {
                    super::request(shellwiz::keywiz::Action::Start);
                    crate::native::wake();
                }
            }
            Event::XinputRawButtonPress(_) => tap = Tap::default(),
            Event::MappingNotify(_) => {
                keys = SUPER.map(|symbol| shared.keycode(symbol));
                shared.take_numbers();
                shared.outdated.store(true, Ordering::Release);
            }
            _ => {}
        }
    }
}

fn wait_for_numbers(shared: &Arc<Shared>, key: Keycode) {
    // Nothing to show when the desktop has all of the number keys.
    if shared.numbers.lock().unwrap().is_empty() {
        return;
    }
    let Some(turn) = shared.holding.lock().unwrap().pressed(key) else {
        return;
    };
    let shared = shared.clone();
    std::thread::spawn(move || {
        std::thread::sleep(SHOW_AFTER);
        if shared.holding.lock().unwrap().still(turn) && crate::bar_keys::show(true) {
            crate::native::wake();
        }
    });
}

/// How long Super is down. Each press has a turn, so that an early release
/// ends what an earlier press was waiting for.
#[derive(Default)]
struct Hold {
    key: Option<Keycode>,
    turn: u64,
}

impl Hold {
    /// The turn of a new press. Nothing while the key is down already.
    fn pressed(&mut self, key: Keycode) -> Option<u64> {
        (self.key != Some(key)).then(|| {
            self.key = Some(key);
            self.turn += 1;
            self.turn
        })
    }

    fn released(&mut self, key: Keycode) -> bool {
        let ours = self.key == Some(key);
        if ours {
            self.key = None;
        }
        ours
    }

    fn still(&self, turn: u64) -> bool {
        self.key.is_some() && self.turn == turn
    }
}

/// A Super press and release with nothing in between. X11 times are
/// milliseconds that wrap around.
#[derive(Default)]
struct Tap(Option<(Keycode, u32)>);

impl Tap {
    fn pressed(&mut self, key: Keycode, is_super: bool, time: u32) {
        self.0 = match self.0 {
            // Holding the key repeats it and keeps the first time.
            Some((held, since)) if held == key => Some((held, since)),
            None if is_super => Some((key, time)),
            _ => None,
        };
    }

    fn released(&mut self, key: Keycode, time: u32) -> bool {
        self.0.take().is_some_and(|(held, since)| {
            held == key && u128::from(time.wrapping_sub(since)) < TAP.as_millis()
        })
    }
}

/// Auto-repeat arrives as a release and a press at the same moment.
#[derive(Default)]
struct Repeat(Option<(Keycode, u32)>);

impl Repeat {
    fn released(&mut self, key: Keycode, time: u32) {
        self.0 = Some((key, time));
    }
    fn is_repeat(&mut self, key: Keycode, time: u32) -> bool {
        self.0
            .take()
            .is_some_and(|(last, at)| last == key && time.wrapping_sub(at) <= 1)
    }
}

/// The key that types `symbol` without modifiers, or with them if none does.
fn find_keycode(first: Keycode, width: usize, symbols: &[u32], symbol: u32) -> Option<Keycode> {
    let row = symbols
        .chunks_exact(width.max(1))
        .position(|row| row[0] == symbol)
        .or_else(|| {
            symbols
                .chunks_exact(width.max(1))
                .position(|row| row.contains(&symbol))
        })?;
    first.checked_add(u8::try_from(row).ok()?)
}

/// Converts the key codes in KeyWiz profiles to X11 key symbols.
fn keysym(key: u16) -> Option<u32> {
    Some(match key {
        0x0d => 0xff0d,
        0x1b => 0xff1b,
        0x20 => 0x20,
        0x21 => 0xff55,
        0x22 => 0xff56,
        0x23 => 0xff57,
        0x24 => 0xff50,
        // Left, up, right, down have the same order in both systems.
        0x25..=0x28 => 0xff51 + u32::from(key - 0x25),
        0x30..=0x39 => u32::from(key),
        0x41..=0x5a => u32::from(key) + 0x20,
        0x70..=0x79 => 0xffbe + u32::from(key - 0x70),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_keywiz_default_has_an_x11_key() {
        for (_, shortcut) in shellwiz::keywiz::Settings::default().bindings() {
            assert!(keysym(shortcut.key).is_some(), "{}", shortcut.label());
        }
        assert_eq!(keysym(b'F'.into()), Some(u32::from(b'f')));
        assert_eq!(keysym(0x79), Some(0xffc7));
        assert_eq!(keysym(0x5b), None);
    }

    #[test]
    fn keycodes_prefer_the_unshifted_symbol() {
        let symbols = [0x31, 0x21, 0x61, 0x41, 0x21, 0x31];
        assert_eq!(find_keycode(10, 2, &symbols, 0x31), Some(10));
        assert_eq!(find_keycode(10, 2, &symbols, 0x21), Some(12));
        assert_eq!(find_keycode(10, 2, &symbols, 0x41), Some(11));
        assert_eq!(find_keycode(10, 2, &symbols, 0x7a), None);
    }

    #[test]
    fn only_a_short_press_of_super_alone_is_a_tap() {
        let mut tap = Tap::default();
        tap.pressed(133, true, 100);
        assert!(tap.released(133, 180));
        // Super + E, and Super pressed while another key is held.
        tap.pressed(133, true, 100);
        tap.pressed(26, false, 150);
        assert!(!tap.released(26, 160));
        assert!(!tap.released(133, 180));
        // A long hold, with key repeat.
        tap.pressed(133, true, 100);
        tap.pressed(133, true, 600);
        assert!(!tap.released(133, 900));
        // The clock wraps.
        tap.pressed(133, true, u32::MAX - 10);
        assert!(tap.released(133, 40));
    }

    #[test]
    fn holding_a_shortcut_runs_it_once() {
        let mut repeat = Repeat::default();
        assert!(!repeat.is_repeat(40, 10));
        repeat.released(40, 500);
        assert!(repeat.is_repeat(40, 500));
        repeat.released(40, 600);
        assert!(!repeat.is_repeat(40, 900));
    }

    #[test]
    fn numbers_show_only_while_the_same_press_of_super_lasts() {
        let mut hold = Hold::default();
        let first = hold.pressed(133).unwrap();
        assert_eq!(hold.pressed(133), None);
        assert!(hold.still(first));
        assert!(!hold.released(26));
        assert!(hold.released(133));
        assert!(!hold.still(first));
        // Pressed again within the wait of the first press.
        let second = hold.pressed(133).unwrap();
        assert!(!hold.still(first) && hold.still(second));
    }
}
