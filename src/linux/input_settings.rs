//! Hands the choices about keyboard, mouse, touchpad and windows to our own
//! window manager. In other desktops their own programs read them.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    thread,
};

use crate::{
    control,
    model::{Appearance, NewWindows},
    pages::layouts,
    wm::ours::{
        self, Ask,
        messages::{
            Choosing, DragWith, Habits, OnHeader, Opening, Pad, PadClick, PadOn, Pointing, Scroll,
            Typing,
        },
    },
};

const MOUSE: &str = "org.gnome.desktop.peripherals.mouse";
const PAD: &str = "org.gnome.desktop.peripherals.touchpad";
const KEYS: &str = "org.gnome.desktop.peripherals.keyboard";
const LAYOUTS: &str = "org.gnome.desktop.input-sources";
const SHORTCUTS: &str = "org.gnome.desktop.wm.keybindings";
const WINDOWS: &str = "org.gnome.desktop.wm.preferences";
const LOOKS: &str = "org.gnome.desktop.interface";

/// Reads a part of the settings, as it is told to the window manager.
type Read = fn() -> Vec<Ask>;

/// Sends everything once, and again whenever something changes.
pub fn follow() {
    let shared: [(&str, Read); 6] = [
        (MOUSE, pointing),
        (PAD, pointing),
        (KEYS, typing),
        (LAYOUTS, typing),
        (WINDOWS, windows),
        (LOOKS, pointer),
    ];
    for (schema, read) in shared {
        thread::spawn(move || {
            control::watch(schema, None, |_| {
                let Some(ours) = ours::get() else { return };
                for ask in read() {
                    if let Err(error) = ours.ask(&ask) {
                        crate::log(&error);
                    }
                }
            });
        });
    }
}

/// The same for what we keep ourselves.
pub fn use_windows(look: &Appearance) {
    static TOLD: Mutex<Option<(bool, u8, NewWindows)>> = Mutex::new(None);
    let Some(ours) = ours::get() else { return };
    let now = (look.snap_edges, look.stick_within, look.new_windows);
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    if *told == Some(now) {
        return;
    }
    let moving = Ask::Moving {
        snap: look.snap_edges,
        stick: look.stick_within.into(),
    };
    let at = match look.new_windows {
        NewWindows::Middle => Opening::Middle,
        NewWindows::Room => Opening::Room,
        NewWindows::Pointer => Opening::Pointer,
    };
    let asks = [moving, Ask::Opening { at }];
    if asks.iter().all(|ask| ours.ask(ask).is_ok()) {
        *told = Some(now);
    }
}

fn pointer() -> Vec<Ask> {
    let values = Values::of(LOOKS);
    let theme = values.text("cursor-theme");
    let size = values.number("cursor-size");
    size.filter(|_| !theme.is_empty())
        .map(|size| Ask::Pointer {
            theme: theme.into(),
            size,
        })
        .into_iter()
        .collect()
}

fn windows() -> Vec<Ask> {
    let values = Values::of(WINDOWS);
    let count = values.number("num-workspaces");
    let count = count.map(|count| Ask::Workspaces { count });
    let habits = (!values.0.is_empty()).then(|| Ask::Habits(habits(&values)));
    count.into_iter().chain(habits).collect()
}

fn habits(values: &Values) -> Habits {
    let click = |key| match values.text(key) {
        "toggle-maximize" => OnHeader::Size,
        "toggle-maximize-horizontally" => OnHeader::Wide,
        "toggle-maximize-vertically" => OnHeader::Tall,
        "minimize" => OnHeader::Minimize,
        "lower" => OnHeader::Behind,
        "menu" => OnHeader::Menu,
        _ => OnHeader::Nothing,
    };
    Habits {
        choosing: match values.text("focus-mode") {
            "sloppy" => Choosing::Pointer,
            "mouse" => Choosing::Always,
            _ => Choosing::Click,
        },
        raise: values.on("auto-raise"),
        double: click("action-double-click-titlebar"),
        middle: click("action-middle-click-titlebar"),
        right: click("action-right-click-titlebar"),
        drag_with: match values.text("mouse-button-modifier") {
            "<Super>" | "<Mod4>" => DragWith::Super,
            "<Alt>" | "<Mod1>" => DragWith::Alt,
            "<Control>" | "<Primary>" => DragWith::Ctrl,
            _ => DragWith::Nothing,
        },
    }
}

/// Keeps a number of workspaces that was chosen outside of Settings.
pub fn keep_workspaces(count: usize) {
    thread::spawn(move || {
        if let Err(error) = control::set(WINDOWS, "num-workspaces", &count.to_string()) {
            crate::log(&error);
        }
    });
}

/// The values of one place in the settings, by key.
struct Values(HashMap<String, String>);

impl Values {
    fn of(schema: &str) -> Self {
        let all = control::all(schema).into_iter();
        let own = all.filter_map(|(name, value)| {
            let (found, key) = name.split_once(' ')?;
            (found == schema).then(|| (key.to_owned(), value))
        });
        Self(own.collect())
    }

    fn text(&self, key: &str) -> &str {
        self.0.get(key).map_or("", |value| control::plain(value))
    }

    fn on(&self, key: &str) -> bool {
        self.text(key) == "true"
    }

    fn number<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        self.text(key).parse().ok()
    }
}

fn pointing() -> Vec<Ask> {
    let mouse = common(&Values::of(MOUSE));
    let pad = Values::of(PAD);
    vec![Ask::Mouse(mouse), Ask::Touchpad(touchpad(&pad, &mouse))]
}

fn common(values: &Values) -> Pointing {
    Pointing {
        speed: values.number("speed").unwrap_or(0.0),
        even: match values.text("accel-profile") {
            "flat" => Some(true),
            "adaptive" => Some(false),
            _ => None,
        },
        left_handed: values.on("left-handed"),
        natural: values.on("natural-scroll"),
        middle: values.on("middle-click-emulation"),
    }
}

fn touchpad(values: &Values, mouse: &Pointing) -> Pad {
    if values.0.is_empty() {
        return Pad::default();
    }
    Pad {
        pointing: Pointing {
            left_handed: match values.text("left-handed") {
                "left" => true,
                "right" => false,
                _ => mouse.left_handed,
            },
            ..common(values)
        },
        on: match values.text("send-events") {
            "disabled" => PadOn::Never,
            "disabled-on-external-mouse" => PadOn::WithoutMouse,
            _ => PadOn::Always,
        },
        tap: values.on("tap-to-click"),
        drag: values.on("tap-and-drag"),
        rest: values.on("disable-while-typing"),
        scroll: if values.on("two-finger-scrolling-enabled") {
            Scroll::TwoFingers
        } else if values.on("edge-scrolling-enabled") {
            Scroll::Edge
        } else {
            Scroll::Off
        },
        click: match values.text("click-method") {
            "areas" => Some(PadClick::Corner),
            "fingers" => Some(PadClick::TwoFingers),
            _ => None,
        },
    }
}

fn typing() -> Vec<Ask> {
    let status = layouts::read();
    if let Err(error) = &status {
        crate::log(error);
    }
    let shortcuts = |key| {
        let printed = control::get(SHORTCUTS, key).unwrap_or_default();
        control::strings(&printed)
    };
    let (layouts, options) = status.map_or_else(
        |_| Default::default(),
        |status| {
            let sources = status.sources.into_iter();
            // The others are input methods, which need a program of their own.
            let layouts = sources.filter(|source| source.kind == "xkb");
            (layouts.map(|source| source.id).collect(), status.options)
        },
    );
    vec![Ask::Typing(Typing {
        layouts,
        options,
        model: String::new(),
        repeat: repeat(&Values::of(KEYS)),
        next: shortcuts("switch-input-source"),
        back: shortcuts("switch-input-source-backward"),
    })]
}

fn repeat(values: &Values) -> Option<(u32, u32)> {
    if values.0.is_empty() {
        return Some((400, 33));
    }
    let time = |key, standard| values.number(key).unwrap_or(standard);
    values
        .on("repeat")
        .then(|| (time("delay", 500), time("repeat-interval", 30)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(lines: &str) -> Values {
        let pairs = lines.lines().filter_map(|line| line.trim().split_once(' '));
        Values(pairs.map(|(k, v)| (k.to_owned(), v.to_owned())).collect())
    }

    #[test]
    fn a_mouse_is_read_from_the_settings() {
        let mouse = common(&values(
            "accel-profile 'flat'\nleft-handed true\nspeed -0.25\nnatural-scroll false",
        ));
        assert_eq!((mouse.speed, mouse.even), (-0.25, Some(true)));
        assert!(mouse.left_handed && !mouse.natural && !mouse.middle);
        assert_eq!(common(&values("accel-profile 'default'")).even, None);
    }

    #[test]
    fn habits_are_read_from_the_settings() {
        let read = habits(&values(
            "action-double-click-titlebar 'lower'\naction-right-click-titlebar 'menu'\n\
             action-middle-click-titlebar 'toggle-shade'\nfocus-mode 'sloppy'\n\
             auto-raise true\nmouse-button-modifier '<Alt>'",
        ));
        let clicks = (read.double, read.middle, read.right);
        assert_eq!(
            clicks,
            (OnHeader::Behind, OnHeader::Nothing, OnHeader::Menu)
        );
        assert_eq!((read.choosing, read.raise), (Choosing::Pointer, true));
        assert_eq!(read.drag_with, DragWith::Alt);
    }

    #[test]
    fn a_touchpad_can_use_the_hand_of_the_mouse() {
        let left = Pointing {
            left_handed: true,
            ..Pointing::default()
        };
        let pad = |lines: &str| touchpad(&values(lines), &left);
        assert!(pad("left-handed 'mouse'").pointing.left_handed);
        assert!(!pad("left-handed 'right'").pointing.left_handed);
        let read = pad(
            "send-events 'disabled-on-external-mouse'\ntap-to-click true\nclick-method 'areas'\n\
             two-finger-scrolling-enabled false\nedge-scrolling-enabled true",
        );
        assert_eq!((read.on, read.scroll), (PadOn::WithoutMouse, Scroll::Edge));
        assert_eq!((read.tap, read.click), (true, Some(PadClick::Corner)));
        // A computer without these settings still has a touchpad that works.
        assert_eq!(pad(""), Pad::default());
    }

    #[test]
    fn keys_repeat_only_when_wanted() {
        let on = values("repeat true\ndelay uint32 250\nrepeat-interval uint32 20");
        assert_eq!(repeat(&on), Some((250, 20)));
        assert_eq!(repeat(&values("repeat false\ndelay uint32 250")), None);
        assert_eq!(repeat(&values("")), Some((400, 33)));
    }
}
