//! Everything the program does when it is asked by name.
//!
//! Shortcuts, the command line, screen corners, swipes and the search in Start
//! choose from this list. A new command is one entry here.
use crate::{Action, layouts::Command as Layout};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use shellwiz::keywiz::Action as Key;
use wiz_ui::Icon;

pub struct Command {
    /// Never changes, because people's own shortcuts start it by this name.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub id: &'static str,
    pub title: &'static str,
    /// Other words that find it. Search leaves out a command without any.
    pub words: &'static str,
    pub icon: Icon,
    pub action: Action,
    /// The shortcut of KeyWiz that does the same.
    key: Option<Key>,
}

/// The name says which one it is.
impl PartialEq for Command {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Command {}

impl std::fmt::Debug for Command {
    fn fmt(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        to.write_str(self.id)
    }
}

impl Command {
    const fn new(id: &'static str, title: &'static str, icon: Icon, action: Action) -> Self {
        Self {
            id,
            title,
            words: "",
            icon,
            action,
            key: None,
        }
    }

    const fn found_by(mut self, words: &'static str) -> Self {
        self.words = words;
        self
    }

    const fn key(mut self, key: Key) -> Self {
        self.key = Some(key);
        self
    }

    /// Open work can get lost, so this is only done when somebody picks it.
    pub fn ends_session(&self) -> bool {
        #[cfg(not(windows))]
        {
            use crate::power_menu::Power;
            matches!(
                self.action,
                Action::Power(Power::SignOut | Power::Restart | Power::ShutDown)
            )
        }
        #[cfg(windows)]
        false
    }
}

const KEYS: Action = if cfg!(target_os = "linux") {
    Action::SettingsPage("shortcuts")
} else {
    Action::KeyWiz
};

pub static ALL: &[Command] = &[
    Command::new("start", "Start", Icon::Grid, Action::Toggle).key(Key::Start),
    Command::new("files", "Files", Icon::Folder, Action::Files).key(Key::FileWiz),
    Command::new(
        "task-manager",
        "Task manager",
        Icon::List,
        Action::TaskManager,
    )
    .key(Key::TaskManager),
    Command::new("keys", "Change shortcuts", Icon::Edit, KEYS).key(Key::KeyWiz),
    Command::new("settings", "Settings", Icon::Settings, Action::Settings)
        .found_by("control panel options preferences system")
        .key(Key::Settings),
    Command::new(
        "notifications",
        "Notifications",
        Icon::Bell,
        Action::Notifications,
    )
    .found_by("messages history")
    .key(Key::Notifications),
    Command::new(
        "taskbar",
        "Keyboard to the taskbar",
        Icon::List,
        Action::Taskbar,
    )
    .found_by("focus bar keys keyboard"),
    #[cfg(target_os = "linux")]
    Command::new(
        "desktop",
        "Keyboard to the desktop",
        Icon::Grid,
        Action::DesktopKeys,
    )
    .found_by("focus icons keys keyboard"),
    Command::new("quick", "Quick settings", Icon::Filter, Action::Quick)
        .found_by("volume brightness battery panel"),
    Command::new(
        "networks",
        "Networks nearby",
        Icon::Network,
        Action::Network,
    )
    .found_by("wifi wi-fi wireless connect internet"),
    Command::new("mixer", "Volume of each app", Icon::Audio, Action::Mixer)
        .found_by("mixer sound louder quieter"),
    Command::new("mute", "Sound on or off", Icon::Audio, Action::Mute)
        .found_by("mute unmute silent quiet volume"),
    Command::new("calendar", "Calendar", Icon::Calendar, Action::Calendar)
        .found_by("month week date today"),
    Command::new(
        "clipboard",
        "Clipboard history",
        Icon::Clipboard,
        Action::Clipboard,
    )
    .found_by("paste copied history"),
    Command::new("emoji", "Emoji and symbols", Icon::Edit, Action::Emoji)
        .found_by("smiley sign symbol character arrow euro accent"),
    Command::new(
        "on-screen-keyboard",
        "On-screen keyboard",
        Icon::Keyboard,
        Action::ScreenKeys,
    )
    .found_by("touch virtual tablet keys type"),
    Command::new(
        "shortcuts",
        "List of shortcuts",
        Icon::List,
        Action::Shortcuts,
    )
    .found_by("keyboard keys hotkeys help"),
    #[cfg(target_os = "linux")]
    Command::new("overview", "All open windows", Icon::Grid, Action::Overview)
        .found_by("overview expose workspaces switch task view"),
    Command::new(
        "show-desktop",
        "Show the desktop",
        Icon::Display,
        Action::MinimizeAll,
    )
    .found_by("minimize minimise all windows hide")
    .key(Key::ShowDesktop),
    Command::new(
        "tile",
        "All windows side by side",
        Icon::Grid,
        Action::TileAll,
    )
    .found_by("tile arrange grid order"),
    Command::new(
        "tile-undo",
        "Windows back to their places",
        Icon::Recovery,
        Action::TileUndo,
    )
    .found_by("tile undo arrange untile"),
    Command::new(
        "save-windows",
        "Save the open windows as a set",
        Icon::Copy,
        Action::Windows(crate::window_sets::Wish::Save(None)),
    )
    .found_by("remember layout workspace session restore group"),
    Command::new("snap", "Window layouts", Icon::Grid, Action::SnapLayouts)
        .found_by("snap tile arrange split side")
        .key(Key::SnapLayouts),
    Command::new(
        "snap-left",
        "Window to the left half",
        Icon::Back,
        Action::Snap(Layout::Left),
    )
    .found_by("snap tile split")
    .key(Key::SnapLeft),
    Command::new(
        "snap-right",
        "Window to the right half",
        Icon::Forward,
        Action::Snap(Layout::Right),
    )
    .found_by("snap tile split")
    .key(Key::SnapRight),
    Command::new(
        "maximize",
        "Maximize the window",
        Icon::Up,
        Action::Snap(Layout::Maximize),
    )
    .found_by("maximise large full")
    .key(Key::Maximize),
    Command::new(
        "restore",
        "Restore the window",
        Icon::ChevronDown,
        Action::Snap(Layout::Restore),
    )
    .found_by("smaller size back")
    .key(Key::Restore),
    #[cfg(target_os = "linux")]
    keys::command("volume-up", "Volume up", Icon::Audio, keys::Deed::Volume(5))
        .found_by("louder sound"),
    #[cfg(target_os = "linux")]
    keys::command(
        "volume-down",
        "Volume down",
        Icon::Audio,
        keys::Deed::Volume(-5),
    )
    .found_by("quieter sound"),
    #[cfg(target_os = "linux")]
    keys::command(
        "microphone",
        "Microphone on or off",
        Icon::Headset,
        keys::Deed::Microphone,
    )
    .found_by("mute unmute mic"),
    #[cfg(target_os = "linux")]
    keys::command(
        "brighter",
        "Screen brighter",
        Icon::Up,
        keys::Deed::Light(keys::Light::Screen, 5),
    )
    .found_by("brightness light"),
    #[cfg(target_os = "linux")]
    keys::command(
        "darker",
        "Screen darker",
        Icon::ChevronDown,
        keys::Deed::Light(keys::Light::Screen, -5),
    )
    .found_by("brightness light dim"),
    #[cfg(target_os = "linux")]
    keys::command(
        "play",
        "Play or pause",
        Icon::Play,
        keys::Deed::Music(keys::Press::Toggle),
    )
    .found_by("music song video stop"),
    #[cfg(target_os = "linux")]
    keys::command(
        "next-song",
        "Next song",
        Icon::Forward,
        keys::Deed::Music(keys::Press::Next),
    )
    .found_by("music track skip"),
    #[cfg(target_os = "linux")]
    keys::command(
        "previous-song",
        "Previous song",
        Icon::Back,
        keys::Deed::Music(keys::Press::Previous),
    )
    .found_by("music track before"),
    #[cfg(target_os = "linux")]
    keys::command(
        "next-workspace",
        "Next workspace",
        Icon::Forward,
        keys::Deed::Workspace(keys::Go::Next),
    )
    .found_by("desktop virtual right"),
    #[cfg(target_os = "linux")]
    keys::command(
        "previous-workspace",
        "Previous workspace",
        Icon::Back,
        keys::Deed::Workspace(keys::Go::Back),
    )
    .found_by("desktop virtual left"),
    #[cfg(target_os = "linux")]
    keys::command(
        "screenshot",
        "Screenshot",
        Icon::Image,
        keys::Deed::Shot(keys::Take::Pick),
    )
    .found_by("picture capture print screen snip"),
    #[cfg(target_os = "linux")]
    keys::command(
        "screenshot-area",
        "Screenshot of an area",
        Icon::Scan,
        keys::Deed::Shot(keys::Take::Area),
    )
    .found_by("picture capture snip part"),
    #[cfg(target_os = "linux")]
    keys::command(
        "screenshot-window",
        "Screenshot of the window",
        Icon::Application,
        keys::Deed::Shot(keys::Take::Window),
    )
    .found_by("picture capture print"),
    #[cfg(target_os = "linux")]
    keys::command(
        "screenshot-page",
        "Screenshot of a whole page",
        Icon::Document,
        keys::Deed::Shot(keys::Take::Page),
    )
    .found_by("picture capture long scroll scrolling full window"),
    #[cfg(target_os = "linux")]
    keys::command(
        "screenshot-screen",
        "Screenshot of the screen",
        Icon::Display,
        keys::Deed::Shot(keys::Take::Screen),
    )
    .found_by("picture capture print whole"),
    #[cfg(target_os = "linux")]
    keys::command(
        "copy-text",
        "Copy text from the screen",
        Icon::Text,
        keys::Deed::Shot(keys::Take::Text),
    )
    .found_by("words letters read recognize ocr picture screenshot"),
    #[cfg(target_os = "linux")]
    keys::command(
        "pick-color",
        "Pick a color",
        Icon::Edit,
        keys::Deed::Shot(keys::Take::Color),
    )
    .found_by("colour picker pipette hex"),
    #[cfg(target_os = "linux")]
    keys::command(
        "record",
        "Record the screen",
        Icon::Video,
        keys::Deed::Shot(keys::Take::Record),
    )
    .found_by("video capture film recording screencast stop"),
    #[cfg(not(windows))]
    Command::new(
        "power",
        "Lock, sleep or shut down",
        Icon::Power,
        Action::PowerMenu,
    ),
    #[cfg(not(windows))]
    power::command("lock", "Lock", Icon::Lock, power::Power::Lock).found_by("screen password away"),
    #[cfg(not(windows))]
    power::command("sleep", "Sleep", Icon::Moon, power::Power::Sleep).found_by("suspend standby"),
    #[cfg(not(windows))]
    power::command("sign-out", "Sign out", Icon::Back, power::Power::SignOut)
        .found_by("log out logout logoff"),
    #[cfg(not(windows))]
    power::command("restart", "Restart", Icon::Refresh, power::Power::Restart)
        .found_by("reboot computer"),
    #[cfg(not(windows))]
    power::command(
        "shut-down",
        "Shut down",
        Icon::Power,
        power::Power::ShutDown,
    )
    .found_by("shutdown power off computer"),
];

#[cfg(not(windows))]
mod power {
    use super::{Action, Command, Icon};
    pub use crate::power_menu::Power;

    pub const fn command(
        id: &'static str,
        title: &'static str,
        icon: Icon,
        power: Power,
    ) -> Command {
        Command::new(id, title, icon, Action::Power(power))
    }
}

/// What the special keys of a keyboard do.
#[cfg(target_os = "linux")]
mod keys {
    use super::{Action, Command, Icon};
    pub(super) use crate::{
        deeds::{Deed, Go},
        pages::monitors::Light,
        panels::players::Command as Press,
        shots::Take,
    };

    pub const fn command(id: &'static str, title: &'static str, icon: Icon, deed: Deed) -> Command {
        Command::new(id, title, icon, Action::Deed(deed))
    }
}

/// What a shortcut from KeyWiz does.
pub fn of_key(key: Key) -> Option<&'static Command> {
    ALL.iter().find(|command| command.key == Some(key))
}

/// What a corner of the screen or a swipe may start. Nobody wants to shut down
/// the computer by accident.
pub fn harmless() -> impl Iterator<Item = &'static Command> {
    ALL.iter().filter(|command| !command.ends_session())
}

/// The command that somebody chose for a corner or a swipe. A file has its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Starts(pub Option<&'static Command>);

impl Starts {
    pub const NOTHING: Self = Self(None);

    /// Nothing, where this system does not have the command.
    pub fn named(id: &str) -> Self {
        Self(harmless().find(|command| command.id == id))
    }
}

impl Serialize for Starts {
    fn serialize<S: Serializer>(&self, target: S) -> Result<S::Ok, S::Error> {
        target.serialize_str(self.0.map_or("", |command| command.id))
    }
}

impl<'de> Deserialize<'de> for Starts {
    fn deserialize<D: Deserializer<'de>>(source: D) -> Result<Self, D::Error> {
        let id = String::deserialize(source)?;
        let starts = Self::named(&id);
        if starts.0.is_none() && !id.is_empty() {
            return Err(D::Error::custom("no such command"));
        }
        Ok(starts)
    }
}

/// Messages between our processes that ask for a command.
#[cfg(target_os = "linux")]
const CODES: usize = 2000;

#[cfg(target_os = "linux")]
pub fn code(id: &str) -> Option<usize> {
    let index = ALL.iter().position(|command| command.id == id)?;
    Some(CODES + index)
}

#[cfg(target_os = "linux")]
pub fn of_code(code: usize) -> Option<&'static Command> {
    ALL.get(code.checked_sub(CODES)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn names_are_unique_and_can_be_typed() {
        let ids: HashSet<_> = ALL.iter().map(|command| command.id).collect();
        let titles: HashSet<_> = ALL.iter().map(|command| command.title).collect();
        assert_eq!((ids.len(), titles.len()), (ALL.len(), ALL.len()));
        assert!(ids.iter().all(|id| {
            id.chars()
                .all(|letter| letter.is_ascii_lowercase() || letter == '-')
        }));
    }

    #[test]
    fn a_choice_is_kept_by_its_name() {
        for command in harmless() {
            let text = serde_json::to_string(&Starts(Some(command))).unwrap();
            assert_eq!(text, format!("\"{}\"", command.id));
            let read: Starts = serde_json::from_str(&text).unwrap();
            assert_eq!(read, Starts(Some(command)));
        }
        let nothing: Starts = serde_json::from_str("\"\"").unwrap();
        assert_eq!(nothing, Starts::NOTHING);
        // From a newer version, or one that ends the session.
        for wrong in ["\"something-new\"", "\"shut-down\"", "7"] {
            assert!(serde_json::from_str::<Starts>(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn every_shortcut_has_one_command() {
        for key in Key::ALL {
            let count = ALL.iter().filter(|command| command.key == Some(key));
            assert_eq!(count.count(), 1, "{key:?}");
        }
    }
}
