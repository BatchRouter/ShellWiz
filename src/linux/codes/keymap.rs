//! What a key types with the modifiers that are held, by the XKB tables.

use std::time::Duration;
use x11rb::{
    protocol::xkb::{ConnectionExt as _, KeySymMap, KeyType, MapPart, VMod},
    rust_connection::RustConnection,
};

/// The keyboard that the person types on, whichever that is.
pub const CORE: u16 = 0x100;
pub const SHIFT: u16 = 1;
pub const LOCK: u16 = 2;
pub const CONTROL: u16 = 4;
pub const ALT: u16 = 8;
pub const SUPER: u16 = 64;
/// Alt Gr.
pub const THIRD: u16 = 128;

/// The modifier that a key with this symbol holds, or 0.
pub fn holds(symbol: u32) -> u16 {
    match symbol {
        0xffe1 | 0xffe2 => SHIFT,
        0xffe3 | 0xffe4 => CONTROL,
        0xffe7..=0xffea => ALT,
        0xffeb..=0xffee => SUPER,
        0xfe03 => THIRD,
        _ => 0,
    }
}

/// How long a key is held before apps get it again, if nothing says.
const REPEATS: Duration = Duration::from_millis(400);

/// The same from the X server.
pub fn repeats_after(connection: &RustConnection) -> Duration {
    let reply = connection.xkb_get_controls(CORE);
    let reply = reply.ok().and_then(|cookie| cookie.reply().ok());
    let delay = reply.map(|reply| Duration::from_millis(reply.repeat_delay.into()));
    delay.filter(|delay| !delay.is_zero()).unwrap_or(REPEATS)
}

#[derive(Default)]
pub struct Keymap {
    first: u8,
    keys: Vec<KeySymMap>,
    types: Vec<KeyType>,
}

impl Keymap {
    pub fn read(connection: &RustConnection) -> Option<Self> {
        let parts = MapPart::KEY_TYPES | MapPart::KEY_SYMS;
        let none = MapPart::from(0u16);
        let reply = connection
            .xkb_get_map(
                CORE,
                parts,
                none,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                VMod::from(0u16),
                0,
                0,
                0,
                0,
                0,
                0,
            )
            .ok()?
            .reply()
            .ok()?;
        Some(Self {
            first: reply.first_key_sym,
            keys: reply.map.syms_rtrn?,
            types: reply.map.types_rtrn?,
        })
    }

    fn key(&self, code: u8) -> Option<&KeySymMap> {
        self.keys.get(usize::from(code.checked_sub(self.first)?))
    }

    /// The symbol of a key in a layout, and whether Caps Lock was taken into
    /// account by it.
    pub fn symbol(&self, code: u8, group: u8, mods: u16) -> (u32, bool) {
        let nothing = (0, false);
        let Some(key) = self.key(code) else {
            return nothing;
        };
        let groups = key.group_info & 0x0f;
        if groups == 0 {
            return nothing;
        }
        let group = group % groups;
        let kind = key.kt_index.get(usize::from(group));
        let Some(kind) = kind.and_then(|at| self.types.get(usize::from(*at))) else {
            return nothing;
        };
        let used = u16::from(kind.mods_mask);
        let level = kind
            .map
            .iter()
            .find(|entry| entry.active && u16::from(entry.mods_mask) == mods & used)
            .map_or(0, |entry| entry.level);
        let at = usize::from(group) * usize::from(key.width) + usize::from(level);
        let symbol = key.syms.get(at).copied().unwrap_or(0);
        (symbol, used & LOCK != 0)
    }

    /// The first key that types this symbol on its own.
    pub fn code(&self, symbol: u32) -> Option<u8> {
        let keys = self.keys.iter().zip(self.first..=u8::MAX);
        let mut found = keys.filter(|(key, _)| key.syms.first() == Some(&symbol));
        found.next().map(|(_, code)| code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use x11rb::protocol::xkb::KTMapEntry;

    fn two_levels() -> KeyType {
        KeyType {
            mods_mask: (SHIFT as u8).into(),
            mods_mods: 0u8.into(),
            mods_vmods: 0u16.into(),
            num_levels: 2,
            has_preserve: false,
            map: vec![KTMapEntry {
                active: true,
                mods_mask: (SHIFT as u8).into(),
                level: 1,
                mods_mods: 0u8.into(),
                mods_vmods: 0u16.into(),
            }],
            preserve: Vec::new(),
        }
    }

    #[test]
    fn shift_and_the_layout_choose_the_symbol() {
        let map = Keymap {
            first: 8,
            keys: vec![KeySymMap {
                kt_index: [0; 4],
                group_info: 2,
                width: 2,
                syms: vec![0x3b, 0x3a, 0xf6, 0xd6],
            }],
            types: vec![two_levels()],
        };
        assert_eq!(map.symbol(8, 0, 0).0, 0x3b);
        assert_eq!(map.symbol(8, 0, SHIFT | CONTROL).0, 0x3a);
        assert_eq!(map.symbol(8, 1, 0).0, 0xf6);
        assert_eq!(map.symbol(8, 3, SHIFT), (0xd6, false));
        assert_eq!(map.symbol(7, 0, 0).0, 0);
        assert_eq!(map.symbol(9, 0, 0).0, 0);
        assert_eq!((map.code(0x3b), map.code(0x61)), (Some(8), None));
    }
}
