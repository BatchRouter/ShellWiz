//! Everything the program does when it is asked by name.
//!
//! Shortcuts, the command line and the search in Start choose from this list,
//! and gestures and screen corners will too. A new command is one entry here.
use crate::{Action, layouts::Command as Layout};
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
        Icon::Info,
        Action::Notifications,
    )
    .found_by("messages history")
    .key(Key::Notifications),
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
    Command::new("calendar", "Calendar", Icon::Table, Action::Calendar)
        .found_by("month week date today"),
    Command::new(
        "shortcuts",
        "List of shortcuts",
        Icon::List,
        Action::Shortcuts,
    )
    .found_by("keyboard keys hotkeys help"),
    Command::new(
        "show-desktop",
        "Show the desktop",
        Icon::View,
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
    #[cfg(not(windows))]
    power::command("lock", "Lock", Icon::Lock, power::Power::Lock).found_by("screen password away"),
    #[cfg(not(windows))]
    power::command("sleep", "Sleep", Icon::Stop, power::Power::Sleep).found_by("suspend standby"),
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
        Icon::Close,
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

/// What a shortcut from KeyWiz does.
pub fn of_key(key: Key) -> Option<&'static Command> {
    ALL.iter().find(|command| command.key == Some(key))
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
    fn every_shortcut_has_one_command() {
        for key in Key::ALL {
            let count = ALL.iter().filter(|command| command.key == Some(key));
            assert_eq!(count.count(), 1, "{key:?}");
        }
    }
}
