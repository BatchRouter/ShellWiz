//! What the keys on the screen ask the system: which signs the layout in use
//! has on each key, and how a key is pressed in the app in use.

use super::{
    layout::{Layout, Marks},
    press::Send,
};
use crate::{
    emoji::typing,
    wm::ours::{self, Ask},
};
use std::{
    sync::{
        LazyLock, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
    },
    thread,
    time::Duration,
};
use x11rb::{
    connection::Connection,
    protocol::{
        xkb::{self, ConnectionExt as _},
        xproto::{KEY_PRESS_EVENT, KEY_RELEASE_EVENT},
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};
use xkeysym::Keysym;

/// X and XKB count keys from 8 on.
const FIRST: u8 = 8;
/// The keys that can write something.
const LAST: u8 = 127;
/// How often another layout is looked for while the keys are on show.
const LOOK: Duration = Duration::from_millis(500);

pub const NOT_HERE: &str = "This desktop does not let programs type into other apps.";

/// Whether keys can be pressed for other apps here.
pub fn possible() -> bool {
    ours::get().is_some() || std::env::var_os("WAYLAND_DISPLAY").is_none()
}

/// The accent mark that a key leaves for the next letter.
const DEAD: &[(u32, char)] = &[
    (0xfe50, '`'),
    (0xfe51, '´'),
    (0xfe52, '^'),
    (0xfe53, '~'),
    (0xfe54, '¯'),
    (0xfe55, '˘'),
    (0xfe56, '˙'),
    (0xfe57, '¨'),
    (0xfe58, '˚'),
    (0xfe59, '˝'),
    (0xfe5a, 'ˇ'),
    (0xfe5b, '¸'),
    (0xfe5c, '˛'),
];

fn sign(symbol: u32) -> Option<char> {
    if let Some((_, mark)) = DEAD.iter().find(|(dead, _)| *dead == symbol) {
        return Some(*mark);
    }
    let sign = Keysym::new(symbol).key_char()?;
    (!sign.is_control() && !sign.is_whitespace()).then_some(sign)
}

/// Turns what the system says into what is drawn.
pub fn layout_of(symbols: impl IntoIterator<Item = (u8, [u32; 4])>) -> Layout {
    let keys = symbols.into_iter().filter_map(|(code, symbols)| {
        let marks: Marks = symbols.map(sign);
        marks[0].is_some().then_some((code, marks))
    });
    Layout {
        keys: keys.collect(),
    }
}

static NOW: Mutex<Layout> = Mutex::new(Layout { keys: Vec::new() });
static WATCHED: AtomicBool = AtomicBool::new(false);

fn now() -> MutexGuard<'static, Layout> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

fn keep(layout: Layout) {
    let mut now = now();
    if *now != layout {
        *now = layout;
        drop(now);
        crate::native::wake();
    }
}

/// What our window manager answers.
pub fn heard(symbols: Vec<(u8, [u32; 4])>) {
    keep(layout_of(symbols));
}

/// The layout in use. Empty until it was read, which wakes the window.
pub fn layout() -> Layout {
    if !WATCHED.swap(true, Ordering::AcqRel) {
        match ours::get() {
            Some(ours) => {
                // Asked for again when the keys are shown the next time, and
                // when the window manager says that the layout changed.
                if let Err(error) = ours.ask(&Ask::Keymap) {
                    crate::log(&error);
                }
            }
            None => drop(thread::spawn(watch)),
        }
    }
    now().clone()
}

static TOUCHED: AtomicBool = AtomicBool::new(false);

/// A finger touched a place where text is written.
pub fn text_touched() {
    TOUCHED.store(true, Ordering::Release);
    crate::native::wake();
}

/// Whether that happened since it was asked last.
pub fn take_text_touched() -> bool {
    TOUCHED.swap(false, Ordering::AcqRel)
}

/// The keys are away, so nothing needs to be looked at.
pub fn rest() {
    if ours::get().is_some() {
        WATCHED.store(false, Ordering::Release);
    }
}

/// The layout may be another one now.
pub fn changed() {
    if let Some(ours) = ours::get()
        && super::is_open()
        && let Err(error) = ours.ask(&Ask::Keymap)
    {
        crate::log(&error);
    }
}

fn watch() {
    match x11rb::connect(None) {
        Ok((connection, _)) => {
            while super::is_open() {
                match read(&connection) {
                    Ok(symbols) => keep(layout_of(symbols)),
                    Err(error) => {
                        crate::log(&format!("The keyboard layout is not known: {error}"));
                        break;
                    }
                }
                thread::sleep(LOOK);
            }
        }
        Err(error) => crate::log(&format!("The keyboard layout is not known: {error}")),
    }
    WATCHED.store(false, Ordering::Release);
}

/// Each key with its symbols.
type Symbols = Vec<(u8, [u32; 4])>;

fn read(connection: &RustConnection) -> Result<Symbols, Box<dyn std::error::Error>> {
    connection.xkb_use_extension(1, 0)?.reply()?;
    let keyboard = u16::from(xkb::ID::USE_CORE_KBD);
    let group = u8::from(connection.xkb_get_state(keyboard)?.reply()?.group);
    let none = xkb::MapPart::from(0_u16);
    let map = connection
        .xkb_get_map(
            keyboard,
            xkb::MapPart::KEY_SYMS,
            none,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            xkb::VMod::from(0_u16),
            0,
            0,
            0,
            0,
            0,
            0,
        )?
        .reply()?;
    let first = map.first_key_sym;
    let keys = map.map.syms_rtrn.unwrap_or_default();
    let all = keys
        .into_iter()
        .zip(first..=u8::MAX)
        .filter_map(|(key, code)| {
            let number = code
                .checked_sub(FIRST)
                .filter(|code| (1..=LAST).contains(code))?;
            let width = usize::from(key.width);
            let groups = key.group_info & 0x0f;
            // A key with fewer layouts than are chosen keeps its first one.
            let group = if group < groups { group } else { 0 };
            let start = usize::from(group) * width;
            let mut signs = [0; 4];
            for (level, sign) in signs.iter_mut().enumerate().take(width) {
                *sign = key.syms.get(start + level).copied().unwrap_or(0);
            }
            Some((number, signs))
        });
    Ok(all.collect())
}

enum Job {
    Keys(Vec<u8>),
    Text(char),
}

/// One after the other, so that letters arrive in the order they were touched.
static TYPING: LazyLock<Sender<Job>> = LazyLock::new(|| {
    let (jobs, coming) = mpsc::channel::<Job>();
    thread::spawn(move || {
        for job in coming {
            if let Err(error) = press(&job) {
                crate::log(&format!("A key was not typed: {error}"));
                say("The key could not be typed.");
            }
        }
    });
    jobs
});

fn say(sentence: &str) {
    crate::app::glance::show(crate::app::glance::Glance::keys(sentence.into()));
}

fn press(job: &Job) -> Result<(), String> {
    if crate::clips::locked() {
        return Err("the screen is locked".into());
    }
    let (connection, screen) = x11rb::connect(None).map_err(text)?;
    let root = connection.setup().roots[screen].root;
    match job {
        Job::Text(sign) => typing::type_text(&mut typing::X11::connect()?, &sign.to_string()),
        Job::Keys(codes) => {
            connection
                .xtest_get_version(2, 2)
                .map_err(text)?
                .reply()
                .map_err(text)?;
            let downs = codes.iter().map(|code| (KEY_PRESS_EVENT, *code));
            let ups = codes.iter().rev().map(|code| (KEY_RELEASE_EVENT, *code));
            // All are sent, also after one that fails, so that none stays down.
            let mut result = Ok(());
            for (kind, code) in downs.chain(ups) {
                let sent = connection
                    .xtest_fake_input(kind, code + FIRST, x11rb::CURRENT_TIME, root, 0, 0, 0)
                    .map_err(text)
                    .and_then(|cookie| cookie.check().map_err(text));
                result = result.and(sent);
            }
            result
        }
    }
}

fn text(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// The keys to press for a stroke, the held ones first.
pub fn codes(code: u8, held: &[super::layout::Modifier]) -> Vec<u8> {
    held.iter().map(|m| m.code()).chain([code]).collect()
}

pub fn send(what: Send) {
    let job = match what {
        Send::Stroke { code, held } => Job::Keys(codes(code, &held)),
        Send::Text(sign) => Job::Text(sign),
    };
    let Some(ours) = ours::get() else {
        if TYPING.send(job).is_err() {
            say("The key could not be typed.");
        }
        return;
    };
    let ask = match job {
        Job::Keys(codes) => Ask::Stroke { codes },
        Job::Text(sign) => {
            let desk = ours.desk();
            let takes = desk
                .windows
                .iter()
                .find(|window| Some(window.id) == desk.active && window.takes_text);
            let Some(window) = takes else {
                // No key has this sign, and this app takes no text.
                match crate::clips::put(&sign.to_string()) {
                    Ok(()) => say("Copied. Paste it with Ctrl+V."),
                    Err(error) => crate::log(&error),
                }
                return;
            };
            Ask::Type {
                id: window.id,
                text: sign.to_string(),
            }
        }
    };
    if let Err(error) = ours.ask(&ask) {
        crate::log(&error);
        say("The key could not be typed.");
    }
}
