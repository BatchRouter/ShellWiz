//! The desktop's keyboard shortcuts in its settings, and recording new ones.
use crate::{
    control::{self, Desktop},
    session, session_keys,
    wm::ours,
};
use eframe::egui;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xinput::{self, ConnectionExt as _, XIEventMask},
        xproto::{ConnectionExt as _, GrabMode, GrabStatus, ModMask},
    },
};
use xkeysym::Keysym;

pub const CATEGORIES: [&str; 9] = [
    "Windows",
    "Workspaces",
    "System",
    "Screenshots",
    "Launchers",
    "Sound and media",
    "Keyboard layouts",
    "Accessibility",
    "Own shortcuts",
];
pub const OWN: usize = 8;

const WINDOWS: usize = 0;
const WORKSPACES: usize = 1;
const SYSTEM: usize = 2;
const SHOTS: usize = 3;
const LAUNCH: usize = 4;
const MEDIA: usize = 5;
const LAYOUTS: usize = 6;
const ACCESS: usize = 7;

/// Which group of settings holds an action.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Group {
    Shell,
    Window,
    Media,
    Tile,
    /// Screenshots, which GNOME keeps with its shell.
    Shot,
}
use Group::{Media as M, Shell as S, Shot as P, Tile as T, Window as W};

#[path = "shortcuts/change.rs"]
mod change;
#[path = "shortcuts/record.rs"]
mod record;
pub use change::{Change, apply};
#[cfg(test)]
use record::*;
pub use record::{Heard, Recorder};

struct Entry {
    category: usize,
    name: &'static str,
    group: Group,
    key: &'static str,
    /// The GNOME key: `=` for the same name, empty when there is none.
    gnome: &'static str,
    common: bool,
}

macro_rules! actions {
    ($($category:ident { $($group:ident $common:literal $key:literal $gnome:literal $name:literal;)* })*) => {
        const ACTIONS: &[Entry] = &[$($(Entry {
            category: $category, name: $name, group: $group, key: $key, gnome: $gnome, common: $common != 0,
        },)*)*];
    };
}

actions! {
    WINDOWS {
        W 1 "close" "=" "Close window";
        W 1 "switch-windows" "switch-applications" "Switch between windows";
        W 1 "show-desktop" "=" "Show the desktop";
        W 1 "toggle-maximized" "=" "Maximize or restore";
        W 1 "maximize" "=" "Maximize";
        W 1 "minimize" "=" "Minimize";
        T 1 "push-tile-left" "toggle-tiled-left" "Tile to the left";
        T 1 "push-tile-right" "toggle-tiled-right" "Tile to the right";
        W 1 "push-tile-up" "" "Tile upwards";
        W 1 "push-tile-down" "" "Tile downwards";
        W 0 "unmaximize" "=" "Restore from maximized";
        W 0 "toggle-fullscreen" "=" "Full screen on or off";
        W 0 "switch-windows-backward" "switch-applications-backward" "Switch between windows, backwards";
        W 0 "switch-group" "=" "Switch windows of one app";
        W 0 "switch-group-backward" "=" "Switch windows of one app, backwards";
        W 0 "switch-panels" "=" "Switch windows on all workspaces";
        W 0 "switch-panels-backward" "=" "Switch on all workspaces, backwards";
        W 0 "activate-window-menu" "=" "Window menu";
        W 0 "begin-move" "=" "Move window";
        W 0 "begin-resize" "=" "Resize window";
        W 0 "move-to-center" "=" "Center window";
        W 0 "move-to-monitor-left" "=" "Move to the monitor on the left";
        W 0 "move-to-monitor-right" "=" "Move to the monitor on the right";
        W 0 "move-to-monitor-up" "=" "Move to the monitor above";
        W 0 "move-to-monitor-down" "=" "Move to the monitor below";
        W 0 "move-to-corner-nw" "=" "Move to the top left corner";
        W 0 "move-to-corner-ne" "=" "Move to the top right corner";
        W 0 "move-to-corner-sw" "=" "Move to the bottom left corner";
        W 0 "move-to-corner-se" "=" "Move to the bottom right corner";
        W 0 "move-to-side-w" "=" "Move to the left edge";
        W 0 "move-to-side-e" "=" "Move to the right edge";
        W 0 "move-to-side-n" "=" "Move to the top edge";
        W 0 "move-to-side-s" "=" "Move to the bottom edge";
        W 0 "raise" "=" "Bring window to the front";
        W 0 "lower" "=" "Send window to the back";
        W 0 "toggle-above" "=" "Always on top on or off";
        W 0 "toggle-on-all-workspaces" "=" "Show window on all workspaces";
        W 0 "toggle-shaded" "=" "Roll window up or down";
        W 0 "maximize-vertically" "=" "Maximize height";
        W 0 "maximize-horizontally" "=" "Maximize width";
        W 0 "increase-opacity" "" "Make window more solid";
        W 0 "decrease-opacity" "" "Make window more see-through";
    }
    WORKSPACES {
        W 1 "switch-to-workspace-left" "=" "Workspace to the left";
        W 1 "switch-to-workspace-right" "=" "Workspace to the right";
        W 1 "switch-to-workspace-up" "=" "Overview of workspaces";
        W 1 "switch-to-workspace-down" "=" "Overview of windows";
        W 1 "move-to-workspace-left" "=" "Move window one workspace left";
        W 1 "move-to-workspace-right" "=" "Move window one workspace right";
        W 0 "move-to-workspace-up" "=" "Move window one workspace up";
        W 0 "move-to-workspace-down" "=" "Move window one workspace down";
        W 0 "move-to-workspace-new" "" "Move window to a new workspace";
        W 0 "switch-to-workspace-1" "=" "Go to workspace 1";
        W 0 "switch-to-workspace-2" "=" "Go to workspace 2";
        W 0 "switch-to-workspace-3" "=" "Go to workspace 3";
        W 0 "switch-to-workspace-4" "=" "Go to workspace 4";
        W 0 "switch-to-workspace-5" "=" "Go to workspace 5";
        W 0 "switch-to-workspace-6" "=" "Go to workspace 6";
        W 0 "switch-to-workspace-7" "=" "Go to workspace 7";
        W 0 "switch-to-workspace-8" "=" "Go to workspace 8";
        W 0 "switch-to-workspace-9" "=" "Go to workspace 9";
        W 0 "switch-to-workspace-10" "=" "Go to workspace 10";
        W 0 "switch-to-workspace-11" "=" "Go to workspace 11";
        W 0 "switch-to-workspace-12" "=" "Go to workspace 12";
        W 0 "move-to-workspace-1" "=" "Move window to workspace 1";
        W 0 "move-to-workspace-2" "=" "Move window to workspace 2";
        W 0 "move-to-workspace-3" "=" "Move window to workspace 3";
        W 0 "move-to-workspace-4" "=" "Move window to workspace 4";
        W 0 "move-to-workspace-5" "=" "Move window to workspace 5";
        W 0 "move-to-workspace-6" "=" "Move window to workspace 6";
        W 0 "move-to-workspace-7" "=" "Move window to workspace 7";
        W 0 "move-to-workspace-8" "=" "Move window to workspace 8";
        W 0 "move-to-workspace-9" "=" "Move window to workspace 9";
        W 0 "move-to-workspace-10" "=" "Move window to workspace 10";
        W 0 "move-to-workspace-11" "=" "Move window to workspace 11";
        W 0 "move-to-workspace-12" "=" "Move window to workspace 12";
    }
    SYSTEM {
        M 1 "screensaver" "=" "Lock the screen";
        M 1 "logout" "=" "Log out";
        M 1 "shutdown" "" "Shut down";
        W 1 "panel-run-dialog" "=" "Run a command";
        M 0 "suspend" "=" "Sleep";
        M 0 "hibernate" "=" "Hibernate";
        M 0 "restart-cinnamon" "" "Restart the desktop";
        W 0 "switch-monitor" "" "Change the screen arrangement";
        W 0 "rotate-monitor" "" "Rotate the screen";
        M 0 "video-rotation-lock" "rotate-video-lock" "Lock screen rotation";
        M 0 "screen-brightness-up" "=" "Screen brighter";
        M 0 "screen-brightness-down" "=" "Screen darker";
        M 0 "kbd-brightness-toggle" "keyboard-brightness-toggle" "Keyboard light on or off";
        M 0 "kbd-brightness-up" "keyboard-brightness-up" "Keyboard light brighter";
        M 0 "kbd-brightness-down" "keyboard-brightness-down" "Keyboard light darker";
        M 0 "touchpad-toggle" "=" "Touchpad on or off";
        M 0 "touchpad-on" "=" "Touchpad on";
        M 0 "touchpad-off" "=" "Touchpad off";
        M 0 "battery" "battery-status" "Battery details";
        S 0 "show-desklets" "" "Show desktop widgets";
        S 0 "pointer-next-monitor" "" "Pointer to the next monitor";
        S 0 "pointer-previous-monitor" "" "Pointer to the previous monitor";
        S 0 "looking-glass-keybinding" "" "Desktop debugger";
    }
    SHOTS {
        P 1 "screenshot" "show-screenshot-ui" "Picture of the screen";
        P 1 "area-screenshot" "" "Picture of an area";
        P 1 "window-screenshot" "screenshot-window" "Picture of a window";
        M 0 "screenshot-clip" "" "Copy a picture of the screen";
        M 0 "area-screenshot-clip" "" "Copy a picture of an area";
        M 0 "window-screenshot-clip" "" "Copy a picture of a window";
        W 0 "toggle-recording" "" "Record the screen (after a desktop restart)";
    }
    LAUNCH {
        M 1 "terminal" "=" "Terminal";
        M 1 "home" "=" "Home folder";
        M 1 "www" "=" "Web browser";
        M 0 "email" "=" "Email";
        M 0 "calculator" "=" "Calculator";
        M 0 "search" "=" "Search";
        M 0 "help" "=" "Help";
    }
    MEDIA {
        M 1 "volume-up" "=" "Volume up";
        M 1 "volume-down" "=" "Volume down";
        M 1 "volume-mute" "=" "Mute sound";
        M 1 "mic-mute" "=" "Mute microphone";
        M 1 "play" "=" "Play";
        M 1 "next" "=" "Next track";
        M 1 "previous" "=" "Previous track";
        M 0 "pause" "=" "Pause";
        M 0 "stop" "=" "Stop";
        M 0 "media" "=" "Media player";
        M 0 "eject" "=" "Eject disc";
        M 0 "audio-rewind" "playback-rewind" "Rewind";
        M 0 "audio-forward" "playback-forward" "Fast forward";
        M 0 "audio-repeat" "playback-repeat" "Repeat";
        M 0 "audio-random" "playback-random" "Shuffle";
        M 0 "volume-up-quiet" "=" "Volume up without a sound";
        M 0 "volume-down-quiet" "=" "Volume down without a sound";
        M 0 "mute-quiet" "volume-mute-quiet" "Mute without a sound";
    }
    LAYOUTS {
        W 1 "switch-input-source" "=" "Next layout";
        W 1 "switch-input-source-backward" "=" "Previous layout";
        W 0 "switch-input-source-0" "" "First layout";
        W 0 "switch-input-source-1" "" "Second layout";
        W 0 "switch-input-source-2" "" "Third layout";
        W 0 "switch-input-source-3" "" "Fourth layout";
    }
    ACCESS {
        S 1 "magnifier-zoom-in" "magnifier-zoom-in" "Zoom in";
        S 1 "magnifier-zoom-out" "magnifier-zoom-out" "Zoom out";
        S 0 "magnifier-zoom-reset" "" "Normal zoom";
        M 1 "screenreader" "=" "Screen reader on or off";
        M 1 "on-screen-keyboard" "=" "On-screen keyboard on or off";
        M 0 "increase-text-size" "=" "Larger text";
        M 0 "decrease-text-size" "=" "Smaller text";
        M 0 "toggle-contrast" "=" "High contrast on or off";
    }
}

/// Where one desktop keeps its shortcuts.
struct Flavor {
    shell: &'static str,
    window: &'static str,
    media: &'static str,
    tile: &'static str,
    shots: &'static str,
    /// The list of own shortcuts.
    list: (&'static str, &'static str),
    custom: &'static str,
    folder: &'static str,
    /// GNOME lists full paths, Cinnamon only the last part.
    full_paths: bool,
}

const CINNAMON: Flavor = Flavor {
    shell: "org.cinnamon.desktop.keybindings",
    window: "org.cinnamon.desktop.keybindings.wm",
    media: "org.cinnamon.desktop.keybindings.media-keys",
    tile: "org.cinnamon.desktop.keybindings.wm",
    shots: "org.cinnamon.desktop.keybindings.media-keys",
    list: ("org.cinnamon.desktop.keybindings", "custom-list"),
    custom: "org.cinnamon.desktop.keybindings.custom-keybinding",
    folder: "/org/cinnamon/desktop/keybindings/custom-keybindings/",
    full_paths: false,
};

const GNOME: Flavor = Flavor {
    // The magnifier keys are with the media keys there.
    shell: "org.gnome.settings-daemon.plugins.media-keys",
    window: "org.gnome.desktop.wm.keybindings",
    media: "org.gnome.settings-daemon.plugins.media-keys",
    tile: "org.gnome.mutter.keybindings",
    shots: "org.gnome.shell.keybindings",
    list: (
        "org.gnome.settings-daemon.plugins.media-keys",
        "custom-keybindings",
    ),
    custom: "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding",
    folder: "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/",
    full_paths: true,
};

fn flavor() -> Option<&'static Flavor> {
    match control::desktop() {
        Desktop::Cinnamon => Some(&CINNAMON),
        Desktop::Gnome => Some(&GNOME),
        _ => None,
    }
}

impl Flavor {
    fn schema(&self, group: Group) -> &'static str {
        match group {
            S => self.shell,
            W => self.window,
            M => self.media,
            T => self.tile,
            P => self.shots,
        }
    }

    /// Every place with shortcuts, each of them once.
    fn schemas(&self) -> Vec<&'static str> {
        let mut all = vec![self.window, self.media];
        for other in [self.shell, self.tile, self.shots] {
            if !all.contains(&other) {
                all.push(other);
            }
        }
        all
    }

    fn key(&self, entry: &Entry) -> &'static str {
        match (self.full_paths, entry.gnome) {
            (false, _) | (true, "=") => entry.key,
            (true, gnome) => gnome,
        }
    }

    /// The settings of one own shortcut.
    fn custom_at(&self, id: &str) -> String {
        format!("{}:{}{id}/", self.custom, self.folder)
    }

    /// The short name in a list entry, such as `custom3`.
    fn id_of<'a>(&self, item: &'a str) -> &'a str {
        if self.full_paths {
            item.trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or(item)
        } else {
            item
        }
    }

    fn item(&self, id: &str) -> String {
        if self.full_paths {
            format!("{}{id}/", self.folder)
        } else {
            id.to_owned()
        }
    }
}

/// One setting that holds keys.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    pub schema: String,
    pub key: String,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub place: Place,
    /// One of `ACTIONS`, by the name it has there. Own shortcuts have none.
    pub action: &'static str,
    pub category: usize,
    pub name: String,
    pub common: bool,
    pub keys: Vec<String>,
    pub default: Vec<String>,
    /// The id and command of an own shortcut.
    pub own: Option<(String, String)>,
    /// The command of an own shortcut names no program.
    pub broken: Option<String>,
}

impl Row {
    pub fn changed(&self) -> bool {
        self.own.is_none() && !same_set(&self.keys, &self.default)
    }
}

#[derive(Clone, Debug)]
pub struct Data {
    pub rows: Vec<Row>,
    pub can_record: bool,
}

/// What `gsettings list-recursively` printed, as (key, value).
fn parse_listing(text: &str) -> Vec<(&str, &str)> {
    text.lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once(' ')?;
            rest.split_once(' ')
        })
        .collect()
}

fn is_list(value: &str) -> bool {
    value.starts_with('[') || value.starts_with('@')
}

/// Key combinations; an empty text means none.
fn keys_in(value: &str) -> Vec<String> {
    let mut keys = control::strings(value);
    keys.retain(|key| !key.is_empty());
    keys
}

const SHIFT: u16 = 1;
const CTRL: u16 = 1 << 2;
const ALT: u16 = 1 << 3;
const SUPER: u16 = 1 << 6;
/// Any modifier this page does not offer. It keeps such keys apart.
const OTHER: u16 = 1 << 15;
/// In the order the desktop writes them.
const MODIFIERS: [(u16, &str, &str); 4] = [
    (SHIFT, "<Shift>", "Shift"),
    (CTRL, "<Primary>", "Ctrl"),
    (ALT, "<Alt>", "Alt"),
    (SUPER, "<Super>", "Super"),
];

/// A written combination as modifiers and key name.
fn parse(text: &str) -> (u16, &str) {
    let (mut modifiers, mut rest) = (0, text);
    while let Some((name, after)) = rest.strip_prefix('<').and_then(|rest| rest.split_once('>')) {
        modifiers |= match name.to_ascii_lowercase().as_str() {
            "shift" => SHIFT,
            "control" | "primary" | "ctrl" | "ctl" => CTRL,
            "alt" | "mod1" => ALT,
            "super" | "mod4" => SUPER,
            _ => OTHER,
        };
        rest = after;
    }
    (modifiers, rest)
}

/// Equal for combinations the keyboard cannot tell apart.
fn meaning(text: &str) -> (u16, String) {
    let (modifiers, key) = parse(text);
    let key = match key.to_ascii_lowercase().as_str() {
        "above_tab" => "grave".into(),
        "prior" => "page_up".into(),
        "next" => "page_down".into(),
        other => other.to_owned(),
    };
    (modifiers, key)
}

pub fn same(a: &str, b: &str) -> bool {
    meaning(a) == meaning(b)
}

fn same_set(a: &[String], b: &[String]) -> bool {
    a.iter().all(|key| b.iter().any(|other| same(key, other)))
        && b.iter().all(|key| a.iter().any(|other| same(key, other)))
}

/// The other rows that use any of these keys.
pub fn users<'a>(rows: &'a [Row], keys: &[String], except: &Place) -> Vec<&'a Row> {
    rows.iter()
        .filter(|row| row.place != *except)
        .filter(|row| {
            row.keys
                .iter()
                .any(|used| keys.iter().any(|key| same(used, key)))
        })
        .collect()
}

/// The names of the caps that show a combination.
pub fn caps(text: &str) -> Vec<String> {
    let (modifiers, key) = parse(text);
    let mut caps: Vec<String> = MODIFIERS
        .iter()
        .filter(|(bit, ..)| modifiers & bit != 0)
        .map(|(.., label)| (*label).to_owned())
        .collect();
    caps.push(key_label(key));
    caps
}

fn key_label(key: &str) -> String {
    let fixed = match key {
        "space" => "Space",
        "equal" => "=",
        "minus" => "-",
        "plus" => "+",
        "comma" => ",",
        "period" => ".",
        "slash" => "/",
        "grave" => "`",
        "Return" => "Enter",
        "Super_L" | "Super_R" => "Super",
        "XF86AudioRaiseVolume" => "Volume up",
        "XF86AudioLowerVolume" => "Volume down",
        "XF86AudioMute" => "Mute",
        "XF86MonBrightnessUp" => "Brightness up",
        "XF86MonBrightnessDown" => "Brightness down",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.into();
    }
    if key.chars().count() == 1 {
        return key.to_uppercase();
    }
    let Some(name) = key.strip_prefix("XF86") else {
        return key.replace('_', " ");
    };
    // `AudioRandomPlay` reads better as three words.
    let mut label = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() && label.ends_with(|last: char| last.is_lowercase()) {
            label.push(' ');
        }
        label.push(letter);
    }
    label.replace('_', " ")
}

/// Whether the name or a key combination has every typed word.
pub fn found(row: &Row, query: &str) -> bool {
    let query = query.to_lowercase();
    let words: Vec<_> = query
        .split(|letter: char| letter.is_whitespace() || letter == '+')
        .filter(|word| !word.is_empty())
        .collect();
    let command = row.own.as_ref().map_or("", |(_, command)| command);
    let text = format!("{} {command}", row.name).to_lowercase();
    words.iter().all(|word| text.contains(word))
        || row.keys.iter().any(|keys| {
            let mut names: Vec<String> = caps(keys)
                .iter()
                .flat_map(|cap| {
                    cap.to_lowercase()
                        .split(' ')
                        .map(String::from)
                        .collect::<Vec<_>>()
                })
                .collect();
            for (cap, other) in [("ctrl", "control"), ("super", "win"), ("enter", "return")] {
                if names.iter().any(|name| name == cap) {
                    names.push(other.into());
                }
            }
            words.iter().all(|word| {
                names
                    .iter()
                    .any(|name| name == word || word.len() >= 3 && name.starts_with(word))
            })
        })
}

/// The first `customN` that is not in the list.
fn next_custom(used: &[&str]) -> String {
    (0..)
        .map(|n| format!("custom{n}"))
        .find(|id| !used.contains(&id.as_str()))
        .unwrap()
}

/// Cinnamon puts this in the list and takes it out again, so the desktop notices.
const DUMMY: &str = "__dummy__";
const LIMIT: Duration = Duration::from_secs(5);

fn listing(schema: &str, defaults: bool) -> Result<String, String> {
    if defaults {
        // Settings kept in memory are the ones the desktop came with.
        let arguments = [
            "GSETTINGS_BACKEND=memory",
            "gsettings",
            "list-recursively",
            schema,
        ];
        control::run("env", &arguments, LIMIT)
    } else {
        control::run("gsettings", &["list-recursively", schema], LIMIT)
    }
}

/// Where to look for changes. Nothing on a desktop that keeps them elsewhere.
pub fn places() -> Vec<&'static str> {
    flavor().map(Flavor::schemas).unwrap_or_default()
}

#[cfg(test)]
pub fn actions() -> impl Iterator<Item = &'static str> {
    ACTIONS.iter().map(|entry| entry.key)
}

const UNREADABLE: &str = "The desktop settings could not be read.";

fn custom_items(flavor: &Flavor) -> Result<Vec<String>, String> {
    let value = control::get(flavor.list.0, flavor.list.1).map_err(|_| UNREADABLE)?;
    Ok(if is_list(&value) {
        control::strings(&value)
    } else {
        Vec::new()
    })
}

pub fn load() -> Result<Data, String> {
    let flavor = flavor().ok_or("This desktop keeps its shortcuts in its own settings.")?;
    let mut now = Vec::new();
    for schema in flavor.schemas() {
        // A desktop may lack one group; the others still work.
        if let Ok(values) = listing(schema, false) {
            let defaults = listing(schema, true).unwrap_or_default();
            now.push((schema, values, defaults));
        }
    }
    if now.is_empty() {
        return Err(UNREADABLE.into());
    }
    // Our own session does these itself, and leaves out what it cannot do.
    let own = session::own() && ours::get().is_some();
    let mut rows: Vec<_> = ACTIONS
        .iter()
        .filter(|entry| !own || session_keys::does(entry.key))
        .filter_map(|entry| {
            let (schema, key) = (flavor.schema(entry.group), flavor.key(entry));
            if key.is_empty() {
                return None;
            }
            let (_, values, defaults) = now.iter().find(|(name, ..)| *name == schema)?;
            let value = |text| {
                parse_listing(text)
                    .into_iter()
                    .find_map(|(found, value)| (found == key).then(|| keys_in(value)))
            };
            let keys = value(values)?;
            Some(Row {
                place: Place {
                    schema: schema.into(),
                    key: key.into(),
                },
                action: entry.key,
                category: entry.category,
                name: entry.name.into(),
                common: entry.common,
                default: value(defaults).unwrap_or_else(|| keys.clone()),
                keys,
                own: None,
                broken: None,
            })
        })
        .collect();
    for item in custom_items(flavor).unwrap_or_default() {
        if item != DUMMY {
            rows.extend(own_row(flavor, flavor.id_of(&item)));
        }
    }
    Ok(Data {
        rows,
        can_record: !control::wayland() && std::env::var_os("DISPLAY").is_some(),
    })
}

fn own_row(flavor: &Flavor, id: &str) -> Option<Row> {
    let schema = flavor.custom_at(id);
    let values = listing(&schema, false).ok()?;
    let values = parse_listing(&values);
    let value = |wanted| {
        values
            .iter()
            .find_map(|(key, value)| (*key == wanted).then_some(*value))
            .unwrap_or_default()
    };
    let text = |wanted| {
        control::strings(value(wanted))
            .into_iter()
            .next()
            .unwrap_or_default()
    };
    let command = text("command");
    Some(Row {
        place: Place {
            schema,
            key: "binding".into(),
        },
        action: "",
        category: OWN,
        name: text("name"),
        common: true,
        keys: keys_in(value("binding")),
        default: Vec::new(),
        broken: program_missing(&command),
        own: Some((id.to_owned(), command)),
    })
}

/// The first word of a command, with its quotes removed.
fn program(command: &str) -> String {
    let command = command.trim_start();
    for quote in ['"', '\''] {
        if let Some(rest) = command.strip_prefix(quote) {
            return rest.split(quote).next().unwrap_or_default().to_owned();
        }
    }
    command
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// The command line for one of our own actions.
pub fn own_command(id: &str) -> String {
    let installed = "shellwiz";
    let program = match std::env::current_exe() {
        Ok(path) if program_missing(installed).is_some() => format!("'{}'", path.display()),
        _ => installed.to_owned(),
    };
    format!("{program} --do {id}")
}

/// The program a command starts with, when there is no such program.
pub fn program_missing(command: &str) -> Option<String> {
    use std::os::unix::fs::PermissionsExt;
    let name = program(command);
    if name.is_empty() {
        return None;
    }
    let runs = |path: &std::path::Path| {
        path.metadata()
            .is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
    };
    let found = match name.strip_prefix("~/") {
        Some(rest) => std::env::var_os("HOME")
            .is_some_and(|home| runs(&std::path::Path::new(&home).join(rest))),
        None if name.contains('/') => runs(name.as_ref()),
        None => std::env::var_os("PATH").is_some_and(|path| {
            std::env::split_paths(&path).any(|folder| runs(&folder.join(&name)))
        }),
    };
    (!found).then_some(name)
}

#[cfg(test)]
#[path = "shortcuts/tests.rs"]
mod tests;
