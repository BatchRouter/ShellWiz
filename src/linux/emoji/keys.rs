//! Types any text on X11: a key that has nothing on it gets the sign for a
//! moment and is given back.

use std::{
    collections::BTreeMap,
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event,
        xproto::{
            AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _, EventMask,
            KEY_PRESS_EVENT, KEY_RELEASE_EVENT, Window,
        },
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

/// Programs read the new keys a moment after they hear of them.
const SETTLE: Duration = Duration::from_millis(40);
/// And must be done with the keys before they are taken away again. This is for
/// programs that cannot be asked.
const READ: Duration = Duration::from_millis(200);
/// A busy program gets this long to answer.
const ANSWER: Duration = Duration::from_secs(2);

type Failed = String;

/// What the X server says about the keys.
pub trait Keyboard {
    /// The keys without any symbol.
    fn free(&mut self) -> Result<Vec<u8>, Failed>;
    /// Puts symbols on keys, or nothing with 0. The keys are in order.
    fn set(&mut self, keys: &[(u8, u32)]) -> Result<(), Failed>;
    fn press(&mut self, key: u8) -> Result<(), Failed>;
    fn pause(&mut self, time: Duration);
    /// Waits until the program in use has read all keys pressed so far.
    fn read(&mut self);
}

/// The number X11 knows a character by.
fn symbol(letter: char) -> u32 {
    let number = u32::from(letter);
    match number {
        // Return and Tab have numbers of their own.
        0x0a => 0xff0d,
        0x09 => 0xff09,
        0x20..=0x7e | 0xa0..=0xff => number,
        _ => 0x0100_0000 + number,
    }
}

/// Types all of the text, and leaves the keys as they were, also when
/// something fails on the way.
pub fn type_text(keyboard: &mut impl Keyboard, text: &str) -> Result<(), Failed> {
    let free = keyboard.free()?;
    if free.is_empty() {
        return Err("no key is free".into());
    }
    let mut left: Vec<char> = text.chars().collect();
    while !left.is_empty() {
        // As many characters as there are free keys for them.
        let mut keys: BTreeMap<char, u8> = BTreeMap::new();
        let mut taken = 0;
        for letter in &left {
            if !keys.contains_key(letter) {
                let Some(key) = free.get(keys.len()) else {
                    break;
                };
                keys.insert(*letter, *key);
            }
            taken += 1;
        }
        let batch: Vec<char> = left.drain(..taken).collect();
        let typed = batch_of(keyboard, &batch, &keys);
        let given_back = keyboard.set(&on_keys(&keys, |_| 0));
        typed.and(given_back)?;
    }
    Ok(())
}

/// What to put on each key, with the keys in order.
fn on_keys(keys: &BTreeMap<char, u8>, what: impl Fn(char) -> u32) -> Vec<(u8, u32)> {
    let mut all: Vec<_> = keys.iter().map(|(one, key)| (*key, what(*one))).collect();
    all.sort_unstable();
    all
}

fn batch_of(
    keyboard: &mut impl Keyboard,
    batch: &[char],
    keys: &BTreeMap<char, u8>,
) -> Result<(), Failed> {
    keyboard.set(&on_keys(keys, symbol))?;
    keyboard.pause(SETTLE);
    for letter in batch {
        keyboard.press(keys[letter])?;
    }
    keyboard.read();
    Ok(())
}

pub struct X11 {
    connection: RustConnection,
    root: u32,
}

impl X11 {
    pub fn connect() -> Result<Self, Failed> {
        let (connection, screen) = x11rb::connect(None).map_err(text)?;
        let root = connection.setup().roots[screen].root;
        connection
            .xtest_get_version(2, 2)
            .map_err(text)?
            .reply()
            .map_err(text)?;
        // The answers of programs go to the root window.
        let hears = ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY);
        connection
            .change_window_attributes(root, &hears)
            .map_err(text)?;
        Ok(Self { connection, root })
    }

    fn numbers(&self, window: Window, property: u32, kind: AtomEnum) -> Option<Vec<u32>> {
        let asked = self
            .connection
            .get_property(false, window, property, kind, 0, 64);
        let reply = asked.ok()?.reply().ok()?;
        Some(reply.value32()?.collect())
    }

    /// Asks the window in use whether it is still there, as window managers do.
    /// It answers after all that came before. `None` when it cannot be asked.
    fn ask(&self) -> Option<()> {
        let atom = |name: &[u8]| {
            let asked = self.connection.intern_atom(false, name);
            Some(asked.ok()?.reply().ok()?.atom)
        };
        let protocols = atom(b"WM_PROTOCOLS")?;
        let ping = atom(b"_NET_WM_PING")?;
        let active = atom(b"_NET_ACTIVE_WINDOW")?;
        let active = self.numbers(self.root, active, AtomEnum::WINDOW)?;
        let window = *active.first().filter(|window| **window != NONE)?;
        let knows = self.numbers(window, protocols, AtomEnum::ATOM)?;
        if !knows.contains(&ping) {
            return None;
        }
        // Only has to differ from what the window manager asks with.
        let ours = std::process::id() ^ 0x5a5a_0000;
        let question = ClientMessageEvent::new(32, window, protocols, [ping, ours, window, 0, 0]);
        self.connection
            .send_event(false, window, EventMask::NO_EVENT, question)
            .ok()?;
        self.connection.flush().ok()?;
        let until = Instant::now() + ANSWER;
        while Instant::now() < until {
            match self.connection.poll_for_event().ok()? {
                Some(Event::ClientMessage(answer))
                    if answer.type_ == protocols
                        && answer.data.as_data32()[..2] == [ping, ours] =>
                {
                    return Some(());
                }
                Some(_) => {}
                None => thread::sleep(Duration::from_millis(5)),
            }
        }
        // It hangs. There is nothing better to wait for.
        Some(())
    }

    /// Whether this window still has the keyboard.
    pub fn has_focus(&self, window: isize) -> bool {
        let focus = self.connection.get_input_focus();
        let focus = focus.ok().and_then(|cookie| cookie.reply().ok());
        focus.is_some_and(|reply| reply.focus as isize == window && reply.focus != NONE)
    }
}

/// Takes characters back with Backspace, types the text, and goes left to
/// where the cursor belongs.
pub fn type_over(
    keyboard: &mut impl Keyboard,
    (back, times): (u8, usize),
    text: &str,
    (left, after): (u8, usize),
) -> Result<(), Failed> {
    for _ in 0..times {
        keyboard.press(back)?;
    }
    type_text(keyboard, text)?;
    for _ in 0..after {
        keyboard.press(left)?;
    }
    Ok(())
}

fn text(error: impl std::fmt::Display) -> Failed {
    error.to_string()
}

impl Keyboard for X11 {
    fn free(&mut self) -> Result<Vec<u8>, Failed> {
        let setup = self.connection.setup();
        let (first, last) = (setup.min_keycode, setup.max_keycode);
        let map = self
            .connection
            .get_keyboard_mapping(first, last - first + 1)
            .map_err(text)?
            .reply()
            .map_err(text)?;
        let per = usize::from(map.keysyms_per_keycode).max(1);
        let free = map.keysyms.chunks(per).zip(first..=last);
        let free = free.filter(|(symbols, _)| symbols.iter().all(|symbol| *symbol == NONE));
        Ok(free.map(|(_, key)| key).collect())
    }

    fn set(&mut self, keys: &[(u8, u32)]) -> Result<(), Failed> {
        // Every program reads all keys again after each request, so keys that
        // follow each other go together.
        for run in keys.chunk_by(|one, next| one.0 + 1 == next.0) {
            // The same with and without Shift, which may still be held.
            let symbols: Vec<u32> = run.iter().flat_map(|(_, one)| [*one, *one]).collect();
            self.connection
                .change_keyboard_mapping(run.len() as u8, run[0].0, 2, &symbols)
                .map_err(text)?
                .check()
                .map_err(text)?;
        }
        Ok(())
    }

    fn press(&mut self, key: u8) -> Result<(), Failed> {
        for kind in [KEY_PRESS_EVENT, KEY_RELEASE_EVENT] {
            self.connection
                .xtest_fake_input(kind, key, CURRENT_TIME, self.root, 0, 0, 0)
                .map_err(text)?
                .check()
                .map_err(text)?;
        }
        Ok(())
    }

    fn pause(&mut self, time: Duration) {
        thread::sleep(time);
    }

    fn read(&mut self) {
        if self.ask().is_none() {
            thread::sleep(READ);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// An X server with a few free keys that can refuse a press.
    #[derive(Default)]
    struct Pretend {
        free: Vec<u8>,
        on: HashMap<u8, u32>,
        typed: Vec<u32>,
        refuse: bool,
    }

    impl Keyboard for Pretend {
        fn free(&mut self) -> Result<Vec<u8>, Failed> {
            Ok(self.free.clone())
        }

        fn set(&mut self, keys: &[(u8, u32)]) -> Result<(), Failed> {
            assert!(keys.is_sorted());
            self.on.extend(keys.iter().copied());
            Ok(())
        }

        fn press(&mut self, key: u8) -> Result<(), Failed> {
            if self.refuse {
                return Err("refused".into());
            }
            self.typed.push(self.on[&key]);
            Ok(())
        }

        fn pause(&mut self, _: Duration) {}

        fn read(&mut self) {}
    }

    fn server(free: &[u8], refuse: bool) -> Pretend {
        Pretend {
            free: free.into(),
            refuse,
            ..Pretend::default()
        }
    }

    #[test]
    fn a_family_is_typed_in_order_and_the_keys_are_given_back() {
        let family = "👨\u{200d}👩\u{200d}👧";
        for free in [&[200, 201, 202, 203, 204, 205][..], &[200, 201], &[200]] {
            let mut server = server(free, false);
            type_text(&mut server, family).unwrap();
            let wanted: Vec<u32> = family.chars().map(symbol).collect();
            assert_eq!(server.typed, wanted, "{free:?}");
            assert!(server.on.values().all(|symbol| *symbol == 0));
        }
    }

    #[test]
    fn a_failure_gives_the_key_back() {
        let mut server = server(&[200], true);
        assert!(type_text(&mut server, "€").is_err());
        assert_eq!(server.on.get(&200), Some(&0));
    }

    #[test]
    fn no_free_key_is_said_and_nothing_is_changed() {
        let mut server = server(&[], false);
        assert!(type_text(&mut server, "a").is_err());
        assert!(server.on.is_empty());
    }

    #[test]
    fn a_code_is_taken_back_before_its_text_and_the_cursor_goes_left() {
        let mut server = server(&[200, 201, 202], false);
        server.on.insert(22, 0xff08);
        server.on.insert(113, 0xff51);
        type_over(&mut server, (22, 2), "a\nb", (113, 1)).unwrap();
        let wanted = [0xff08, 0xff08, 0x61, 0xff0d, 0x62, 0xff51];
        assert_eq!(server.typed, wanted);
    }

    #[test]
    fn letters_of_latin_1_keep_their_number() {
        assert_eq!(symbol('é'), 0xe9);
        assert_eq!(symbol('€'), 0x0100_20ac);
        assert_eq!(symbol('😀'), 0x0101_f600);
    }
}
