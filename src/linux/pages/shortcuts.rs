//! The desktop's keyboard shortcuts in its settings, and recording new ones.
use crate::control::{self, Desktop};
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
}
use Group::{Media as M, Shell as S, Window as W};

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
        W 1 "push-tile-left" "" "Tile to the left";
        W 1 "push-tile-right" "" "Tile to the right";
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
        M 1 "screenshot" "" "Picture of the screen";
        M 1 "area-screenshot" "" "Picture of an area";
        M 1 "window-screenshot" "" "Picture of a window";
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
        }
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
    let mut schemas = vec![flavor.window, flavor.media];
    if flavor.shell != flavor.media {
        schemas.push(flavor.shell);
    }
    let mut now = Vec::new();
    for schema in schemas {
        // A desktop may lack one group; the others still work.
        if let Ok(values) = listing(schema, false) {
            let defaults = listing(schema, true).unwrap_or_default();
            now.push((schema, values, defaults));
        }
    }
    if now.is_empty() {
        return Err(UNREADABLE.into());
    }
    let mut rows: Vec<_> = ACTIONS
        .iter()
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

#[derive(Clone, Debug)]
pub enum Change {
    /// Gives a combination to one action, after taking it from others.
    Add {
        to: Place,
        key: String,
        take: Vec<Place>,
    },
    Remove {
        from: Place,
        key: String,
    },
    /// Back to what the desktop came with.
    Reset {
        to: Place,
        take: Vec<Place>,
    },
    ResetAll(Vec<Place>),
    /// Adds an own shortcut when there is no id.
    Save {
        id: Option<String>,
        name: String,
        command: String,
    },
    Delete(String),
}

const UNSAVED: &str = "The desktop did not save that change.";

/// The value as `gsettings` prints it. The shared helper trims quotes, which
/// would spoil a name that has some.
fn stored(place: &Place) -> Result<String, String> {
    let arguments = ["get", &place.schema, &place.key];
    control::run("gsettings", &arguments, LIMIT)
        .map(|value| value.trim().to_owned())
        .map_err(|_| UNREADABLE.into())
}

fn write(place: &Place, value: &str) -> Result<(), String> {
    control::set(&place.schema, &place.key, value).map_err(|_| UNSAVED)?;
    (control::strings(value) == control::strings(&stored(place)?))
        .then_some(())
        .ok_or_else(|| UNSAVED.into())
}

/// The keys of a place now, and whether it holds a list.
fn read(place: &Place) -> Result<(Vec<String>, bool), String> {
    let value = stored(place)?;
    Ok((keys_in(&value), is_list(&value)))
}

/// Writes each place in turn. When one fails, the earlier ones get their old keys.
fn write_all(changes: &[(Place, Vec<String>)]) -> Result<(), String> {
    let mut done: Vec<(&Place, String)> = Vec::new();
    for (place, keys) in changes {
        let result = read(place).and_then(|(old, list)| {
            let value = |keys: &[String]| {
                if list {
                    control::list(keys)
                } else {
                    control::text(keys.first().map_or("", String::as_str))
                }
            };
            done.push((place, value(&old)));
            write(place, &value(keys))
        });
        if let Err(error) = result {
            for (place, old) in done.iter().rev() {
                let _ = write(place, old);
            }
            return Err(error);
        }
    }
    Ok(())
}

/// Tells the desktop to read the own shortcuts again.
fn touch(flavor: &Flavor) -> Result<(), String> {
    if flavor.full_paths {
        return Ok(());
    }
    let mut items = custom_items(flavor)?;
    match items.iter().position(|item| item == DUMMY) {
        Some(at) => {
            items.remove(at);
        }
        None => items.push(DUMMY.into()),
    }
    save_list(flavor, &items)
}

fn save_list(flavor: &Flavor, items: &[String]) -> Result<(), String> {
    let place = Place {
        schema: flavor.list.0.into(),
        key: flavor.list.1.into(),
    };
    write(&place, &control::list(items))
}

fn reset_own(schema: &str) {
    for key in ["name", "command", "binding"] {
        let _ = control::reset(schema, key);
    }
}

/// Carries out a change. The page reads everything again afterwards.
pub fn apply(change: Change) -> Result<Option<Place>, String> {
    let flavor = flavor().ok_or(UNREADABLE)?;
    let without = |place: Place, key: &str| -> Result<(Place, Vec<String>), String> {
        let (mut keys, _) = read(&place)?;
        keys.retain(|used| !same(used, key));
        Ok((place, keys))
    };
    let own = |places: &[Place]| places.iter().any(|place| place.schema.contains(':'));
    match change {
        Change::Add { to, key, take } => {
            let touched = own(&take) || to.schema.contains(':');
            let mut changes = take
                .into_iter()
                .map(|place| without(place, &key))
                .collect::<Result<Vec<_>, _>>()?;
            let (mut keys, list) = read(&to)?;
            if !list {
                keys.clear();
            }
            keys.retain(|used| !same(used, &key));
            keys.push(key);
            changes.push((to, keys));
            write_all(&changes)?;
            if touched {
                touch(flavor)?;
            }
        }
        Change::Remove { from, key } => {
            let touched = from.schema.contains(':');
            write_all(&[without(from, &key)?])?;
            if touched {
                touch(flavor)?;
            }
        }
        Change::Reset { to, take } => {
            let defaults = listing(&to.schema, true).map_err(|_| UNREADABLE)?;
            let keys = parse_listing(&defaults)
                .into_iter()
                .find_map(|(key, value)| (key == to.key).then(|| keys_in(value)))
                .ok_or(UNREADABLE)?;
            let (mut old, mut changes) = (Vec::new(), Vec::new());
            for place in &take {
                let (mut left, _) = read(place)?;
                old.push((place.clone(), left.clone()));
                left.retain(|used| !keys.iter().any(|key| same(used, key)));
                changes.push((place.clone(), left));
            }
            write_all(&changes)?;
            if control::reset(&to.schema, &to.key).is_err() {
                let _ = write_all(&old);
                return Err(UNSAVED.into());
            }
            if own(&take) {
                touch(flavor)?;
            }
        }
        Change::ResetAll(places) => {
            let failed = places
                .iter()
                .filter(|place| control::reset(&place.schema, &place.key).is_err())
                .count();
            if failed > 0 {
                return Err(format!("{failed} shortcuts could not be put back."));
            }
        }
        Change::Save { id, name, command } => return save(flavor, id, &name, &command).map(Some),
        Change::Delete(id) => {
            let mut items = custom_items(flavor)?;
            items.retain(|item| item != DUMMY && flavor.id_of(item) != id);
            save_list(flavor, &items)?;
            reset_own(&flavor.custom_at(&id));
        }
    }
    Ok(None)
}

fn save(flavor: &Flavor, id: Option<String>, name: &str, command: &str) -> Result<Place, String> {
    let items = custom_items(flavor)?;
    let new = id.is_none();
    let id = id.unwrap_or_else(|| {
        let used: Vec<_> = items.iter().map(|item| flavor.id_of(item)).collect();
        next_custom(&used)
    });
    let schema = flavor.custom_at(&id);
    let place = |key: &str| Place {
        schema: schema.clone(),
        key: key.into(),
    };
    let written = (|| {
        if new {
            // An earlier shortcut with this number may have left keys behind.
            reset_own(&schema);
        }
        write(&place("name"), &control::text(name))?;
        write(&place("command"), &control::text(command))?;
        if new {
            let mut items = items.clone();
            items.push(flavor.item(&id));
            save_list(flavor, &items)
        } else {
            touch(flavor)
        }
    })();
    if written.is_err() && new {
        reset_own(&schema);
    }
    written.map(|()| place("binding"))
}

/// What came of listening for a new combination.
#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    Keys(String),
    Cancelled,
    /// A key that is needed for typing, without a modifier that frees it.
    Typing,
    Failed(&'static str),
}

/// The name the desktop uses for a key symbol.
fn key_name(symbol: u32) -> Option<String> {
    // The library knows several names for these; this is the one in use.
    let fixed = match symbol {
        0xff55 => "Page_Up",
        0xff56 => "Page_Down",
        0xff9a => "KP_Page_Up",
        0xff9b => "KP_Page_Down",
        _ => "",
    };
    if !fixed.is_empty() {
        return Some(fixed.into());
    }
    let name = Keysym::new(symbol).name()?;
    Some(match name.strip_prefix("XF86XK_") {
        Some(rest) => format!("XF86{rest}"),
        None => name.strip_prefix("XK_").unwrap_or(name).to_owned(),
    })
}

fn accelerator(state: u16, symbol: u32) -> Option<String> {
    let mut text: String = MODIFIERS
        .iter()
        .filter(|(bit, ..)| state & bit != 0)
        .map(|(_, written, _)| *written)
        .collect();
    text.push_str(&key_name(symbol)?);
    Some(text)
}

/// Keys a person types or edits with must not be taken away on their own.
fn needed_for_typing(state: u16, symbol: u32) -> bool {
    if state & (CTRL | ALT | SUPER) != 0 {
        return false;
    }
    let printable =
        (0x20..0xfe00).contains(&symbol) || (0x0100_0000..0x0200_0000).contains(&symbol);
    let editing = [0xff08, 0xff09, 0xff0d, 0xffff, 0xff63].contains(&symbol);
    // Home, arrows and pages, and the whole number pad.
    let moving = (0xff50..=0xff57).contains(&symbol) || (0xff80..=0xffb9).contains(&symbol);
    printable || editing || moving
}

/// Follows key presses until they make a combination.
#[derive(Default)]
struct Chord {
    /// Super pressed with nothing else.
    lone: Option<(u8, u32)>,
    main: Option<(u8, u16, u32)>,
}

impl Chord {
    fn press(&mut self, key: u8, state: u16, symbol: u32) {
        // Caps Lock and Num Lock change nothing.
        if [0xff7f, 0xffe5, 0xffe6].contains(&symbol) {
            return;
        }
        let state = state & (SHIFT | CTRL | ALT | SUPER);
        let modifier = (0xffe1..=0xffee).contains(&symbol) || (0xfe01..=0xfe13).contains(&symbol);
        if modifier {
            if self.lone.is_some_and(|(held, _)| held == key) {
                return;
            }
            let is_super = symbol == 0xffeb || symbol == 0xffec;
            let alone = is_super && state == 0 && self.lone.is_none() && self.main.is_none();
            self.lone = alone.then_some((key, symbol));
        } else if symbol != 0 {
            self.lone = None;
            self.main = Some((key, state, symbol));
        }
    }

    /// The answer, once the key that completes it comes up again.
    fn release(&mut self, key: u8) -> Option<Heard> {
        let (state, symbol) = match (self.main, self.lone) {
            (Some((held, state, symbol)), _) if held == key => (state, symbol),
            (None, Some((held, symbol))) if held == key => (0, symbol),
            _ => return None,
        };
        *self = Self::default();
        Some(match accelerator(state, symbol) {
            _ if state == 0 && symbol == 0xff1b => Heard::Cancelled,
            _ if needed_for_typing(state, symbol) => Heard::Typing,
            Some(keys) => Heard::Keys(keys),
            None => Heard::Failed("That key has no name the desktop can use."),
        })
    }
}

const LONGEST: Duration = Duration::from_secs(10);
/// The page is gone when it has not been drawn for this long.
const SILENCE: Duration = Duration::from_secs(1);

/// The keyboard is held while this lives, at most for ten seconds.
pub struct Recorder {
    heard: Receiver<Heard>,
    drawn: Arc<Mutex<Instant>>,
    stop: Arc<AtomicBool>,
}

impl Recorder {
    pub fn start(ctx: &egui::Context) -> Self {
        let (sender, heard) = mpsc::channel();
        let drawn = Arc::new(Mutex::new(Instant::now()));
        let stop = Arc::new(AtomicBool::new(false));
        let (ctx, viewport) = (ctx.clone(), ctx.viewport_id());
        let (seen, stopped) = (drawn.clone(), stop.clone());
        thread::spawn(move || {
            let waiting = || {
                !stopped.load(Ordering::Relaxed)
                    && seen.lock().is_ok_and(|at| at.elapsed() < SILENCE)
            };
            let answer = listen(&waiting, &sender).err();
            if let Some(error) = answer {
                let _ = sender.send(Heard::Failed(error));
            }
            ctx.request_repaint_of(viewport);
        });
        Self { heard, drawn, stop }
    }

    /// Call this on every frame that shows the recording.
    pub fn poll(&self) -> Option<Heard> {
        if let Ok(mut drawn) = self.drawn.lock() {
            *drawn = Instant::now();
        }
        match self.heard.try_recv() {
            Ok(heard) => Some(heard),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Heard::Cancelled),
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

const NO_KEYBOARD: &str = "The keyboard could not be read.";

/// Holds the keyboard on a connection of its own until there is an answer.
/// Closing the connection releases everything, however this returns.
fn listen(waiting: &dyn Fn() -> bool, answer: &mpsc::Sender<Heard>) -> Result<(), &'static str> {
    let broken = |_| NO_KEYBOARD;
    let (connection, screen) = x11rb::connect(None).map_err(|_| NO_KEYBOARD)?;
    let setup = connection.setup();
    let root = setup.roots[screen].root;
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let map = connection
        .get_keyboard_mapping(first, last - first + 1)
        .map_err(broken)?
        .reply()
        .map_err(|_| NO_KEYBOARD)?;
    let width = usize::from(map.keysyms_per_keycode).max(1);
    let symbol = |key: u8| {
        let row = usize::from(key.saturating_sub(first));
        map.keysyms.get(row * width).copied().unwrap_or_default()
    };
    // A click anywhere ends the recording.
    let clicks = xinput::EventMask {
        deviceid: xinput::Device::ALL_MASTER.into(),
        mask: vec![XIEventMask::RAW_BUTTON_PRESS],
    };
    if let Ok(cookie) = connection.xinput_xi_query_version(2, 2)
        && cookie.reply().is_ok()
    {
        let _ = connection.xinput_xi_select_events(root, &[clicks]);
    }
    let started = Instant::now();
    loop {
        let status = connection
            .grab_keyboard(
                false,
                root,
                x11rb::CURRENT_TIME,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
            .map_err(broken)?
            .reply()
            .map_err(|_| NO_KEYBOARD)?
            .status;
        if status == GrabStatus::SUCCESS {
            break;
        }
        if started.elapsed() > SILENCE || !waiting() {
            return Err("Another program is holding the keyboard. Close its menu and try again.");
        }
        thread::sleep(Duration::from_millis(30));
    }
    // The taskbar opens Start on a lone Super press unless someone holds that
    // key, so hold it too. The desktop may hold it already.
    for row in first..=last {
        if matches!(symbol(row), 0xffeb | 0xffec)
            && let Ok(cookie) = connection.grab_key(
                false,
                root,
                ModMask::ANY,
                row,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            )
        {
            let _ = cookie.check();
        }
    }
    let mut chord = Chord::default();
    let heard = 'listen: loop {
        while let Some(event) = connection.poll_for_event().map_err(|_| NO_KEYBOARD)? {
            match event {
                Event::KeyPress(event) => {
                    chord.press(event.detail, event.state.into(), symbol(event.detail));
                }
                Event::KeyRelease(event) => {
                    if let Some(heard) = chord.release(event.detail) {
                        break 'listen heard;
                    }
                }
                Event::XinputRawButtonPress(event) if event.detail <= 3 => {
                    break 'listen Heard::Cancelled;
                }
                _ => {}
            }
        }
        if started.elapsed() >= LONGEST || !waiting() {
            break Heard::Cancelled;
        }
        thread::sleep(Duration::from_millis(10));
    };
    let _ = connection.ungrab_keyboard(x11rb::CURRENT_TIME);
    // Waits until the server has let go, then tells the page.
    let _ = connection.get_input_focus().map(|cookie| cookie.reply());
    let _ = answer.send(heard);
    // The taskbar looks at Super just after it comes up.
    thread::sleep(Duration::from_millis(200));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, key: &str, keys: &[&str]) -> Row {
        Row {
            place: Place {
                schema: "s".into(),
                key: key.into(),
            },
            category: 0,
            name: name.into(),
            common: true,
            keys: keys.iter().map(|key| (*key).into()).collect(),
            default: Vec::new(),
            own: None,
            broken: None,
        }
    }

    #[test]
    fn lists_are_read_as_gsettings_prints_them() {
        let text = "a.b close ['<Alt>F4']\na.b raise @as []\na.b help ['', '<Super>F1']\n";
        let values: Vec<_> = parse_listing(text)
            .into_iter()
            .map(|(key, value)| (key, keys_in(value)))
            .collect();
        assert_eq!(values[0], ("close", vec!["<Alt>F4".to_owned()]));
        assert_eq!(values[1], ("raise", vec![]));
        assert_eq!(values[2], ("help", vec!["<Super>F1".to_owned()]));
        assert_eq!(control::strings(r#""it's \"x\"""#), [r#"it's "x""#]);
        assert_eq!(control::strings(r"'a\'b\\c\u00e9'"), ["a'b\\cé"]);
        // A setting that holds one text.
        assert_eq!(keys_in("'<Super>e'"), ["<Super>e"]);
        assert!(keys_in("''").is_empty());
        assert_eq!(control::list(&[]), "@as []");
        assert_eq!(
            control::strings(&control::list(&["a'b".into(), "c".into()])),
            ["a'b", "c"]
        );
    }

    #[test]
    fn combinations_are_written_as_the_desktop_writes_them() {
        assert_eq!(accelerator(CTRL | ALT, 0x74).unwrap(), "<Primary><Alt>t");
        assert_eq!(
            accelerator(SHIFT | SUPER, 0xff51).unwrap(),
            "<Shift><Super>Left"
        );
        assert_eq!(accelerator(0, 0x1008_ff12).unwrap(), "XF86AudioMute");
        assert_eq!(accelerator(0, 0xff61).unwrap(), "Print");
        assert_eq!(accelerator(SUPER, 0x20).unwrap(), "<Super>space");
        assert_eq!(accelerator(SUPER, 0xff55).unwrap(), "<Super>Page_Up");
        assert_eq!(parse("<Control><Mod4>a"), (CTRL | SUPER, "a"));
    }

    #[test]
    fn combinations_are_compared_by_meaning() {
        assert!(same("<Control><Alt>t", "<Alt><Primary>T"));
        assert!(same("<Mod4>Prior", "<Super>Page_Up"));
        assert!(same("<Alt>Above_Tab", "<Alt>grave"));
        assert!(!same("<Super>t", "t"));
        assert!(!same("<Hyper>t", "t"));
        assert!(same_set(&[], &[]));
        assert!(!same_set(&["a".into()], &[]));
    }

    #[test]
    fn a_conflict_names_every_other_user() {
        let rows = [
            row("Terminal", "terminal", &["<Primary><Alt>t"]),
            row("Mine", "mine", &["<Control><Alt>T"]),
            row("Close", "close", &["<Alt>F4"]),
        ];
        let found = users(&rows, &["<Primary><Alt>t".into()], &rows[0].place);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "Mine");
        assert!(users(&rows, &["<Super>q".into()], &rows[0].place).is_empty());
    }

    #[test]
    fn the_next_own_shortcut_never_reuses_a_number() {
        assert_eq!(next_custom(&[]), "custom0");
        assert_eq!(next_custom(&["custom0", "__dummy__", "custom2"]), "custom1");
        assert_eq!(GNOME.id_of(&GNOME.item("custom4")), "custom4");
    }

    #[test]
    fn search_finds_names_and_keys() {
        let terminal = row("Terminal", "terminal", &["<Primary><Alt>t"]);
        for query in ["term", "ctrl alt t", "Ctrl+Alt+T", "control t"] {
            assert!(found(&terminal, query), "{query}");
        }
        for query in ["ctrl alt x", "super t", "mute"] {
            assert!(!found(&terminal, query), "{query}");
        }
        assert!(found(&row("Sound", "s", &["XF86AudioMute"]), "mute"));
        assert!(found(&row("Menu", "m", &["<Super>Return"]), "win enter"));
        assert_eq!(
            caps("<Shift>XF86AudioRandomPlay"),
            ["Shift", "Audio Random Play"]
        );
    }

    #[test]
    fn every_action_names_a_setting_once() {
        for flavor in [&CINNAMON, &GNOME] {
            let mut seen = std::collections::HashSet::new();
            for entry in ACTIONS {
                let key = flavor.key(entry);
                assert!(entry.category < OWN);
                if !key.is_empty() {
                    assert!(seen.insert((flavor.schema(entry.group), key)), "{key}");
                }
            }
        }
    }

    fn pressed(keys: &[(u8, u16, u32)], released: u8) -> Option<Heard> {
        let mut chord = Chord::default();
        for &(key, state, symbol) in keys {
            chord.press(key, state, symbol);
        }
        chord.release(released)
    }

    #[test]
    fn presses_become_one_combination() {
        let keys = |text: &str| Some(Heard::Keys(text.into()));
        let super_key = (133, 0, 0xffeb);
        assert_eq!(pressed(&[super_key], 133), keys("Super_L"));
        assert_eq!(pressed(&[super_key, super_key], 133), keys("Super_L"));
        let left = (113, SUPER, 0xff51);
        assert_eq!(pressed(&[super_key, left], 113), keys("<Super>Left"));
        // Super let go first, and Super after another modifier.
        assert_eq!(pressed(&[super_key, left], 133), None);
        assert_eq!(pressed(&[(37, 0, 0xffe3), (133, CTRL, 0xffeb)], 133), None);
        // Num Lock and Caps Lock are not part of it.
        assert_eq!(
            pressed(&[(38, 1 << 4 | 2 | CTRL, 0x61)], 38),
            keys("<Primary>a")
        );
        assert_eq!(pressed(&[(9, 0, 0xff1b)], 9), Some(Heard::Cancelled));
        assert_eq!(
            pressed(&[(9, CTRL | ALT, 0xff1b)], 9),
            keys("<Primary><Alt>Escape")
        );
        for symbol in [0x61, 0x31, 0x20, 0xff0d, 0xff09, 0xff08, 0xff52, 0xffb1] {
            assert_eq!(
                pressed(&[(38, SHIFT, symbol)], 38),
                Some(Heard::Typing),
                "{symbol:x}"
            );
        }
        assert_eq!(pressed(&[(67, 0, 0xffbe)], 67), keys("F1"));
    }

    #[test]
    fn a_command_must_start_with_a_program() {
        assert_eq!(program(" 'my tool' --x"), "my tool");
        assert_eq!(program_missing("sh -c true"), None);
        assert_eq!(program_missing("/bin/sh"), None);
        assert_eq!(
            program_missing("no-such-program-here x"),
            Some("no-such-program-here".into())
        );
        assert_eq!(program_missing(""), None);
    }
}
