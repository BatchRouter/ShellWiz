//! Types any text on X11: a key that has nothing on it gets the sign for a
//! moment and is given back.

use std::{collections::HashMap, thread, time::Duration};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        xproto::{ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT},
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

/// Programs read the new keys a moment after they hear of them.
const SETTLE: Duration = Duration::from_millis(40);
/// And must be done with the keys before they are taken away again.
const READ: Duration = Duration::from_millis(200);

type Failed = String;

/// What the X server says about the keys.
pub trait Keyboard {
    /// The keys without any symbol.
    fn free(&mut self) -> Result<Vec<u8>, Failed>;
    /// Puts a symbol on a key, or nothing with 0.
    fn set(&mut self, key: u8, symbol: u32) -> Result<(), Failed>;
    fn press(&mut self, key: u8) -> Result<(), Failed>;
    fn pause(&mut self, time: Duration);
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
        let mut keys: HashMap<char, u8> = HashMap::new();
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
        let mut given_back = Ok(());
        for key in keys.values() {
            given_back = given_back.and(keyboard.set(*key, 0));
        }
        typed.and(given_back)?;
    }
    Ok(())
}

fn batch_of(
    keyboard: &mut impl Keyboard,
    batch: &[char],
    keys: &HashMap<char, u8>,
) -> Result<(), Failed> {
    for (letter, key) in keys {
        keyboard.set(*key, symbol(*letter))?;
    }
    keyboard.pause(SETTLE);
    for letter in batch {
        keyboard.press(keys[letter])?;
    }
    keyboard.pause(READ);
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
        Ok(Self { connection, root })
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

    fn set(&mut self, key: u8, symbol: u32) -> Result<(), Failed> {
        // The same with and without Shift, which may still be held.
        self.connection
            .change_keyboard_mapping(1, key, 2, &[symbol, symbol])
            .map_err(text)?
            .check()
            .map_err(text)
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
}

#[cfg(test)]
mod tests {
    use super::*;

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

        fn set(&mut self, key: u8, symbol: u32) -> Result<(), Failed> {
            self.on.insert(key, symbol);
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
