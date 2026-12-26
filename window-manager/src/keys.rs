//! For the keys on the screen: what the layout in use has on each key, and the
//! keys that the shell presses for a finger.

use std::sync::PoisonError;

use smithay::{
    backend::input::KeyState,
    input::keyboard::{Keycode, xkb},
    utils::{Clock, Monotonic},
};

use crate::{messages::News, state::State};

/// XKB counts keys from 8 on.
const FIRST: u32 = 8;
/// The keys that can write something.
const LAST: u8 = 127;
/// More than a modifier of each kind and a key.
const MOST: usize = 6;

impl State {
    pub fn keymap(&mut self) -> News {
        let Some(keyboard) = self.seat.get_keyboard() else {
            return News::Keymap { keys: Vec::new() };
        };
        let keys = keyboard.with_xkb_state(self, |state| {
            let xkb = state.xkb().lock().unwrap_or_else(PoisonError::into_inner);
            // SAFETY: the keymap is only read, and not kept after the lock.
            symbols(unsafe { xkb.keymap() }, xkb.active_layout().0)
        });
        News::Keymap { keys }
    }

    pub fn stroke(&mut self, codes: &[u8]) {
        if self.locked.is_some() || codes.len() > MOST {
            return;
        }
        let time = Clock::<Monotonic>::new().now().as_millis();
        let code = |code: &u8| Keycode::new(u32::from(*code) + FIRST);
        for key in codes {
            self.key_at(code(key), KeyState::Pressed, time);
        }
        for key in codes.iter().rev() {
            self.key_at(code(key), KeyState::Released, time);
        }
    }
}

fn symbols(keymap: &xkb::Keymap, layout: u32) -> Vec<(u8, [u32; 4])> {
    let all = (1..=LAST).map(|number| {
        let code = Keycode::new(u32::from(number) + FIRST);
        let mut signs = [0; 4];
        for (level, sign) in signs.iter_mut().enumerate() {
            let found = keymap.key_get_syms_by_level(code, layout, level as u32);
            *sign = found.first().map_or(0, |symbol| symbol.raw());
        }
        (number, signs)
    });
    all.filter(|(_, signs)| signs[0] != 0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(name: &str) -> Vec<(u8, [u32; 4])> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(
            &context,
            "",
            "pc105",
            name,
            "",
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        );
        symbols(&keymap.expect("the layouts of the system"), 0)
    }

    #[test]
    fn a_layout_says_what_is_on_its_keys() {
        let of = |all: &[(u8, [u32; 4])], code| {
            let found = all.iter().find(|(own, _)| *own == code);
            found.expect("the key").1
        };
        let (se, de) = (layout("se"), layout("de"));
        // The key right of P has å in Sweden and ü in Germany.
        assert_eq!(of(&se, 26)[..2], [0xe5, 0xc5]);
        assert_eq!(of(&de, 26)[..2], [0xfc, 0xdc]);
        // AltGr and 2.
        assert_eq!(of(&se, 3)[2], u32::from('@'));
        assert_eq!(of(&layout("fr"), 16)[0], u32::from('a'));
    }
}
