//! What the window manager and the shell tell each other: one JSON text per
//! line. The shell reads this file too, so both always mean the same.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

pub use crate::layouts::Manner;
pub use crate::night::Night;

/// Names the socket. Programs started by the window manager find it here.
pub const SOCKET: &str = "WIZ_WINDOWS";

/// Left, top, right and bottom, in the units that windows are laid out in.
pub type Bounds = [i32; 4];

/// Everything that is open. The window manager sends it whenever it changes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Desk {
    /// From the lowest to the one on top.
    pub windows: Vec<Window>,
    /// The window with the keyboard, unless a panel has it.
    pub active: Option<u64>,
    pub screens: Vec<Screen>,
    /// Counted from 0.
    pub workspace: usize,
    pub workspaces: usize,
    /// The lock screen covers everything.
    pub locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Window {
    /// Never used again for another window, and never 0.
    pub id: u64,
    /// 0 when it is not known.
    pub pid: u32,
    pub title: String,
    /// The Wayland app ID or the X11 class.
    pub app: String,
    /// The X11 instance.
    pub instance: String,
    pub area: Bounds,
    pub minimized: bool,
    pub maximized: bool,
    pub fullscreen: bool,
    pub on_top: bool,
    /// In percent. Less lets what is behind it shine through.
    pub solid: u8,
    /// `None` when it is on all workspaces.
    pub workspace: Option<usize>,
    /// The app does not answer any more.
    pub stuck: bool,
    /// It is a dialog of another window.
    pub dialog: bool,
    /// Its app takes text from others, so it can be typed for it.
    #[serde(default)]
    pub takes_text: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Screen {
    pub name: String,
    pub area: Bounds,
    /// Without the bars.
    pub free: Bounds,
    pub scale: f64,
    pub primary: bool,
}

/// The size in pixels, and how many pictures come in a thousand seconds.
pub type Shape = [i32; 3];

/// A display that is plugged in.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Display {
    /// The plug, for example "DP-1".
    pub name: String,
    pub maker: String,
    pub model: String,
    pub serial: String,
    /// It belongs to the computer.
    pub builtin: bool,
    pub shapes: Vec<Shape>,
    pub preferred: usize,
    /// `None` while it is off.
    pub now: Option<Arranged>,
}

/// How one display is used.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Arranged {
    pub name: String,
    pub shape: Shape,
    /// Its corner on the desktop, in units.
    pub at: [i32; 2],
    pub scale: f64,
    /// Quarter turns, and 4 more when it is mirrored first.
    pub turn: u8,
    /// The desktop starts here.
    pub primary: bool,
}

/// Why the displays stay as they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refused {
    /// They do not touch each other.
    Apart,
    Overlap,
    /// The scale leaves too little room, or makes no sense.
    Scale,
    /// These are not the displays that are plugged in.
    Changed,
    /// The graphics card did not take it.
    Card,
}

/// What the window manager says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "snake_case")]
pub enum News {
    Desk(Desk),
    /// The shortcut with this ID was pressed.
    Pressed {
        id: i32,
    },
    /// The Super key was pressed and released with nothing in between.
    Super,
    /// The keyboard layout in use and the locks that are on. The first one says
    /// how it is, and the others that something changed.
    Keyboard(Keyboard),
    /// Each key with its symbols: plain, with Shift, with AltGr and with both.
    /// 0 is nothing.
    Keymap {
        keys: Vec<(u8, [u32; 4])>,
    },
    /// A finger touched a place where text is written.
    TextTouched,
    /// A finger was drawn in from this edge of the screen.
    Edge {
        from: Side,
    },
    /// The picture is in this file, which the shell deletes. It starts with
    /// the width and the height, and then has four bytes for every pixel.
    Captured {
        file: Option<PathBuf>,
    },
    /// The person goes through the open windows with the keyboard.
    Switch {
        step: Step,
    },
    /// The screen is locked and shows no app any more, or it is open. This is
    /// also the answer when it could not be locked.
    Locked {
        on: bool,
    },
    /// All displays that are plugged in.
    Displays {
        all: Vec<Display>,
        /// The layout is new. Without `KeepDisplays` the old one comes back.
        trial: bool,
    },
    /// The answer to `Displays`.
    Arranged {
        refused: Option<Refused>,
    },
    /// A window was dragged into this part of the screen.
    Snapped {
        id: u64,
        part: crate::layouts::Command,
    },
    /// The menu of a window is wanted at this place of the desktop, or only the
    /// layouts, for a pointer that rests on the maximize button.
    Menu {
        id: u64,
        at: [i32; 2],
        layouts: bool,
    },
    /// The pointer rests in this corner of the screen.
    Corner {
        corner: usize,
    },
    /// One of the swipes that do something. The number is its place in `Ask`.
    Swiped {
        way: usize,
    },
    /// The answer to `Night`: the displays that cannot change their colors.
    Tint {
        unable: Vec<String>,
    },
}

/// One step on the way to another window. It starts with Alt and Tab, and ends
/// when Alt is released.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    Next,
    Previous,
    Up,
    Down,
    /// The next window of the same app.
    Same,
    /// Closes the chosen window and goes on.
    Close,
    Cancel,
    Done,
    /// All windows and workspaces at once. The keyboard is not held then.
    Overview,
}

/// A shortcut, with the XKB symbol that the key types on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Key {
    pub id: i32,
    pub symbol: u32,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub logo: bool,
}

/// A shortcut as the settings write it, such as `<Super>space`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Written {
    pub id: i32,
    pub keys: String,
    /// It is pressed again and again while the key is held.
    pub repeats: bool,
    /// It also works on the lock screen.
    pub locked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keyboard {
    pub layout: String,
    pub caps: bool,
    pub num: bool,
}

/// What people are used to do with windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Habits {
    pub choosing: Choosing,
    /// The window that the pointer picks also comes to the front.
    pub raise: bool,
    pub double: OnHeader,
    pub middle: OnHeader,
    pub right: OnHeader,
    pub drag_with: DragWith,
}

impl Default for Habits {
    fn default() -> Self {
        Self {
            choosing: Choosing::Click,
            raise: false,
            double: OnHeader::Size,
            middle: OnHeader::Nothing,
            right: OnHeader::Menu,
            drag_with: DragWith::Nothing,
        }
    }
}

/// Which window gets the keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Choosing {
    /// The one that is clicked.
    #[default]
    Click,
    /// The one under the pointer. Over the desktop it stays the same.
    Pointer,
    /// The one under the pointer, or none.
    Always,
}

/// What a click on a header does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnHeader {
    Nothing,
    /// Maximizes the window, or gives it its size back.
    Size,
    Wide,
    Tall,
    Minimize,
    /// Puts it behind the others.
    Behind,
    Menu,
}

/// The key that lets a window be dragged from anywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DragWith {
    Nothing,
    Super,
    Alt,
    Ctrl,
}

/// Where new windows open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Opening {
    /// In the middle, each one a step further.
    #[default]
    Middle,
    /// Where they cover the least of the others.
    Room,
    Pointer,
}

/// How the keyboard types.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Typing {
    /// Such as `se` or `us+intl`. Without any, the one of the system is used.
    pub layouts: Vec<String>,
    pub model: String,
    /// Such as `compose:ralt`.
    pub options: Vec<String>,
    /// Milliseconds until a held key repeats, and between two of them.
    pub repeat: Option<(u32, u32)>,
    /// Shortcuts for the next layout and the one before, written like
    /// `<Super>space`.
    pub next: Vec<String>,
    pub back: Vec<String>,
}

/// What a mouse and a touchpad have in common.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pointing {
    /// From -1 to 1.
    pub speed: f64,
    /// Whether the pointer goes as far when the hand moves fast. `None` is
    /// what suits the device.
    pub even: Option<bool>,
    pub left_handed: bool,
    /// What is on the screen follows the fingers.
    pub natural: bool,
    /// Left and right together are the middle button.
    pub middle: bool,
}

/// How a touchpad works on top of that.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pad {
    pub pointing: Pointing,
    pub on: PadOn,
    pub tap: bool,
    /// Tap and hold to drag.
    pub drag: bool,
    /// It rests while somebody types.
    pub rest: bool,
    pub scroll: Scroll,
    /// How to click with the right button. `None` is what suits the device.
    pub click: Option<PadClick>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadOn {
    Always,
    WithoutMouse,
    Never,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scroll {
    TwoFingers,
    Edge,
    Off,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadClick {
    Corner,
    TwoFingers,
}

impl Default for Pad {
    fn default() -> Self {
        Self {
            pointing: Pointing {
                natural: true,
                ..Pointing::default()
            },
            on: PadOn::Always,
            tap: true,
            drag: true,
            rest: true,
            scroll: Scroll::TwoFingers,
            click: None,
        }
    }
}

/// A place for something that belongs to an app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    /// The window of the app.
    pub id: u64,
    /// Counted from the corner of the shell's window.
    pub area: Bounds,
}

/// The edge of its screen that a bar is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

/// How the shell shows one of its own windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// An app like all others.
    #[default]
    App,
    /// Behind all windows.
    Desktop,
    /// Always on screen. Large windows leave it free.
    Bar,
    /// In front of everything, for as long as it is open.
    Panel,
    /// In front of everything for a moment. It never gets the keyboard, and
    /// clicks go to what is behind it.
    Glance,
    /// Keys on the screen: in front of everything, takes clicks and touch, and
    /// never the keyboard.
    Keys,
}

/// Swipes that can start something.
pub const SWIPES: usize = 6;

/// What the shell asks for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "do")]
pub enum Ask {
    /// Shows only this window until it is asked to stop, or the one who asks
    /// is gone. Nothing about the windows themselves changes.
    Peek {
        id: Option<u64>,
    },
    /// What is on the keys now. The answer is `News::Keymap`.
    Keymap,
    /// Presses these keys in this order and lets them go in the other, as if
    /// they were typed. The numbers are those Linux has for keys. Only our own
    /// shell is heard, and not while the screen is locked.
    Stroke {
        codes: Vec<u8>,
    },
    Activate {
        id: u64,
    },
    Minimize {
        id: u64,
    },
    Maximize {
        id: u64,
        on: bool,
    },
    Close {
        id: u64,
    },
    /// Puts a window into this area.
    Place {
        id: u64,
        area: Bounds,
    },
    /// Gives a window back the place it had before `Place` or `Maximize`.
    Restore {
        id: u64,
    },
    OnTop {
        id: u64,
        on: bool,
    },
    /// 100 is solid.
    SeeThrough {
        id: u64,
        percent: u8,
    },
    /// `None` shows it on all workspaces.
    MoveTo {
        id: u64,
        workspace: Option<usize>,
    },
    Workspace {
        number: usize,
    },
    Workspaces {
        count: usize,
    },
    /// Types this into that window as soon as it has the keyboard again.
    Type {
        id: u64,
        text: String,
    },
    /// Turns the wheel down over this place of the desktop. Without clicks, the
    /// pointer goes there. With clicks nothing happens when it has left since.
    Scroll {
        at: [i32; 2],
        clicks: u32,
    },
    /// Closes all apps, then ends the session.
    SignOut,
    /// Locks the screen. `Locked` answers.
    Lock,
    /// After so many seconds without anybody the screen turns dark, and so many
    /// later it is locked. `None` means never.
    Idle {
        dark: Option<u32>,
        lock: Option<u32>,
    },
    /// Whether the system may have the screen locked, and whether that also
    /// happens before the computer sleeps.
    Locking {
        on: bool,
        sleep: bool,
    },
    /// Minimizes all windows, or brings back the ones that were.
    ShowDesktop {
        on: bool,
    },
    /// The asking program's window with this title gets a role and a place.
    /// A bar with `reserve` keeps so many units of its `edge` free.
    Dress {
        title: String,
        role: Role,
        area: Option<Bounds>,
        reserve: i32,
        #[serde(default)]
        edge: Side,
    },
    /// Only these parts of that window take clicks, counted from its corner.
    Shape {
        title: String,
        parts: Vec<Bounds>,
    },
    /// Shows live pictures of apps on that window, instead of those before.
    Pictures {
        title: String,
        pictures: Vec<Spot>,
    },
    /// Where the buttons of apps are on that window. Minimized apps go there.
    Buttons {
        title: String,
        buttons: Vec<Spot>,
    },
    /// Asks for a picture of this part of the desktop. `Captured` answers.
    Capture {
        area: Bounds,
        cursor: bool,
    },
    /// Tries another layout. Displays that are not named are off.
    Displays {
        on: Vec<Arranged>,
    },
    /// Keeps the layout that is tried, or takes the old one back.
    KeepDisplays {
        on: bool,
    },
    /// Whether windows move to their places.
    Animate {
        on: bool,
    },
    /// That window gets the keyboard, or gives it back to the last app.
    Keyboard {
        title: String,
        on: bool,
    },
    /// What helps while a window is dragged: parts of the screen at its edges,
    /// and the distance at which windows stick to each other, or 0.
    Moving {
        snap: bool,
        stick: i32,
    },
    Opening {
        at: Opening,
    },
    Habits(Habits),
    /// How all windows of these apps open. Apps are named like in `Window`.
    Manners {
        apps: Vec<(String, Manner)>,
    },
    /// How the next window of this app opens, when it comes within a minute.
    Expect {
        app: String,
        manner: Manner,
    },
    /// Puts an open window where it belongs, above all others.
    Settle {
        id: u64,
        manner: Manner,
    },
    Typing(Typing),
    Mouse(Pointing),
    Touchpad(Pad),
    /// The shortcuts that this program wants to hear about, instead of those
    /// it named before.
    Keys {
        keys: Vec<Key>,
    },
    /// The same for those from the settings.
    Written {
        keys: Vec<Written>,
    },
    /// The corners of the screen that do something, left and right at the top
    /// and then at the bottom, and for how many milliseconds the pointer has
    /// to rest there.
    Corners {
        on: [bool; 4],
        rest: u64,
    },
    /// Whether fingers that go sideways change the workspace, and which of the
    /// other swipes do something: up and down with three fingers, then up,
    /// down, left and right with four.
    Swipes {
        workspaces: bool,
        on: [bool; SWIPES],
    },
    /// The theme of the mouse pointer and its size.
    Pointer {
        theme: String,
        size: u32,
    },
    /// The night light, for all displays. `Tint` answers.
    Night(Night),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_stay_the_same() {
        let ask = Ask::Maximize { id: 7, on: true };
        let text = r#"{"do":"maximize","id":7,"on":true}"#;
        assert_eq!(serde_json::to_string(&ask).unwrap(), text);
        assert_eq!(serde_json::from_str::<Ask>(text).unwrap(), ask);
        let text = r#"{"do":"dress","title":"Bar","role":"bar","area":[0,0,8,4],"reserve":4}"#;
        assert!(matches!(
            serde_json::from_str(text).unwrap(),
            Ask::Dress {
                role: Role::Bar,
                area: Some([0, 0, 8, 4]),
                edge: Side::Bottom,
                ..
            }
        ));
        let text = r#"{"do":"mouse","speed":0.5,"even":null,"left_handed":true,"natural":false,"middle":false}"#;
        assert!(matches!(
            serde_json::from_str(text).unwrap(),
            Ask::Mouse(Pointing {
                left_handed: true,
                even: None,
                ..
            })
        ));
        let text = r#"{"do":"written","keys":[{"id":3,"keys":"<Super>Left","repeats":false,"locked":false}]}"#;
        assert!(matches!(
            serde_json::from_str(text).unwrap(),
            Ask::Written { keys } if keys[0].keys == "<Super>Left"
        ));
        for ask in [
            Ask::Touchpad(Pad::default()),
            Ask::Typing(Typing::default()),
            Ask::Habits(Habits::default()),
            Ask::Opening { at: Opening::Room },
            Ask::Corners {
                on: [true, false, false, true],
                rest: 250,
            },
            Ask::Swipes {
                workspaces: false,
                on: [true, false, true, false, false, true],
            },
            Ask::Night(Night::default()),
            Ask::Manners {
                apps: vec![("org.made.Up".into(), Manner::default())],
            },
            Ask::Pointer {
                theme: "Made up".into(),
                size: 32,
            },
        ] {
            let text = serde_json::to_string(&ask).unwrap();
            assert_eq!(serde_json::from_str::<Ask>(&text).unwrap(), ask);
        }
        assert!(serde_json::from_str::<Ask>(r#"{"do":"format"}"#).is_err());
    }
}
