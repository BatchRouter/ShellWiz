//! The lock screen settings of Cinnamon, or else of GNOME.
use crate::control::{self, Desktop};
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Lock,
    LockOnSleep,
    AskMessage,
    Notifications,
    MediaControls,
    OtherUsers,
    Shortcuts,
    Clock,
    OwnFormats,
    AlbumArt,
    InfoPanel,
    Floating,
}

/// Written text: the message, how time and date look, and their fonts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    Message,
    TimeFormat,
    DateFormat,
    TimeFont,
    DateFont,
    MessageFont,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delay {
    /// Until the idle screen starts. Zero is never.
    Idle,
    /// From the idle screen until it locks. Zero is at once.
    Lock,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Switch(Switch),
    Delay(Delay),
    Text(Text),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timer {
    pub delay: Delay,
    pub seconds: u32,
    /// The smallest and largest number the setting takes.
    pub limits: (u32, u32),
}

/// Only what the installed desktop has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub switches: Vec<(Switch, bool)>,
    pub timers: Vec<Timer>,
    pub message: Option<String>,
    /// The formats and fonts, never the message.
    pub looks: Vec<(Text, String)>,
    /// An administrator has turned locking off altogether.
    pub forbidden: bool,
    /// The idle screen only darkens, which is what GNOME does.
    pub blanks: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Switch(Switch, bool),
    Delay(Delay, u32),
    Text(Text, String),
}

/// Where a desktop keeps a setting.
fn place(desktop: Desktop, setting: Setting) -> Option<(&'static str, &'static str)> {
    const SAVER: &str = "org.cinnamon.desktop.screensaver";
    const GNOME_SAVER: &str = "org.gnome.desktop.screensaver";
    use {Delay::Idle, Setting as S, Switch as W};
    Some(match (desktop, setting) {
        (Desktop::Cinnamon, S::Delay(Idle)) => ("org.cinnamon.desktop.session", "idle-delay"),
        (Desktop::Cinnamon, S::Delay(Delay::Lock)) => (SAVER, "lock-delay"),
        (Desktop::Cinnamon, S::Switch(W::Lock)) => (SAVER, "lock-enabled"),
        (Desktop::Cinnamon, S::Switch(W::LockOnSleep)) => (
            "org.cinnamon.settings-daemon.plugins.power",
            "lock-on-suspend",
        ),
        (Desktop::Cinnamon, S::Switch(W::AskMessage)) => (SAVER, "ask-for-away-message"),
        (Desktop::Cinnamon, S::Switch(W::Notifications)) => (SAVER, "show-notifications"),
        (Desktop::Cinnamon, S::Switch(W::MediaControls)) => (SAVER, "allow-media-control"),
        (Desktop::Cinnamon, S::Switch(W::OtherUsers)) => (SAVER, "user-switch-enabled"),
        (Desktop::Cinnamon, S::Switch(W::Shortcuts)) => (SAVER, "allow-keyboard-shortcuts"),
        (Desktop::Cinnamon, S::Switch(W::Clock)) => (SAVER, "show-clock"),
        (Desktop::Cinnamon, S::Switch(W::OwnFormats)) => (SAVER, "use-custom-format"),
        (Desktop::Cinnamon, S::Switch(W::AlbumArt)) => (SAVER, "show-album-art"),
        (Desktop::Cinnamon, S::Switch(W::InfoPanel)) => (SAVER, "show-info-panel"),
        (Desktop::Cinnamon, S::Switch(W::Floating)) => (SAVER, "floating-widgets"),
        (Desktop::Cinnamon, S::Text(Text::Message)) => (SAVER, "default-message"),
        (Desktop::Cinnamon, S::Text(Text::TimeFormat)) => (SAVER, "time-format"),
        (Desktop::Cinnamon, S::Text(Text::DateFormat)) => (SAVER, "date-format"),
        (Desktop::Cinnamon, S::Text(Text::TimeFont)) => (SAVER, "font-time"),
        (Desktop::Cinnamon, S::Text(Text::DateFont)) => (SAVER, "font-date"),
        (Desktop::Cinnamon, S::Text(Text::MessageFont)) => (SAVER, "font-message"),
        (Desktop::Gnome, S::Delay(Idle)) => ("org.gnome.desktop.session", "idle-delay"),
        (Desktop::Gnome, S::Delay(Delay::Lock)) => (GNOME_SAVER, "lock-delay"),
        (Desktop::Gnome, S::Switch(W::Lock)) => (GNOME_SAVER, "lock-enabled"),
        (Desktop::Gnome, S::Switch(W::LockOnSleep)) => (GNOME_SAVER, "ubuntu-lock-on-suspend"),
        (Desktop::Gnome, S::Switch(W::OtherUsers)) => (GNOME_SAVER, "user-switch-enabled"),
        _ => return None,
    })
}

fn available(setting: Setting) -> Option<(&'static str, &'static str)> {
    place(control::desktop(), setting).filter(|(schema, key)| control::has_key(schema, key))
}

/// Reads `type u` or `range u 1 60`, as `gsettings range` prints them.
fn limits(range: &str) -> Option<(u32, u32)> {
    let mut words = range.split_whitespace();
    match (words.next()?, words.next()?) {
        ("type", "u") => Some((0, u32::MAX)),
        ("type", "i") => Some((0, i32::MAX as u32)),
        ("range", "u" | "i") => {
            let low: i64 = words.next()?.parse().ok()?;
            let high: i64 = words.next()?.parse().ok()?;
            Some((u32::try_from(low.max(0)).ok()?, u32::try_from(high).ok()?))
        }
        _ => None,
    }
}

/// Written as a quoted string, so no message is read as something else.
fn quote(text: &str) -> String {
    let mut out = String::from("'");
    for c in text.chars().filter(|c| !c.is_control()) {
        if matches!(c, '\'' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('\'');
    out
}

fn unreadable() -> String {
    "The lock screen settings could not be read.".into()
}

fn switch(switch: Switch) -> Result<Option<(Switch, bool)>, String> {
    let Some((schema, key)) = available(Setting::Switch(switch)) else {
        return Ok(None);
    };
    let value = control::get(schema, key).map_err(|_| unreadable())?;
    Ok(Some((switch, value == "true")))
}

fn timer(delay: Delay) -> Result<Option<Timer>, String> {
    let Some((schema, key)) = available(Setting::Delay(delay)) else {
        return Ok(None);
    };
    let seconds = control::get(schema, key)
        .ok()
        .and_then(|value| value.parse().ok())
        .ok_or_else(unreadable)?;
    let limits = control::run("gsettings", &["range", schema, key], LIMIT)
        .ok()
        .and_then(|range| limits(&range))
        .ok_or_else(unreadable)?;
    Ok(Some(Timer {
        delay,
        seconds,
        limits,
    }))
}

fn text(text: Text) -> Result<Option<String>, String> {
    let Some((schema, key)) = available(Setting::Text(text)) else {
        return Ok(None);
    };
    control::run("gsettings", &["get", schema, key], LIMIT)
        .ok()
        .and_then(|printed| control::unquote(&printed))
        .map(Some)
        .ok_or_else(unreadable)
}

pub fn read() -> Result<Status, String> {
    if available(Setting::Switch(Switch::Lock)).is_none() {
        return Err("This desktop keeps its lock screen where these settings cannot reach.".into());
    }
    let mut status = Status {
        message: text(Text::Message)?,
        blanks: control::desktop() == Desktop::Gnome,
        ..Status::default()
    };
    for each in [
        Switch::Lock,
        Switch::LockOnSleep,
        Switch::AskMessage,
        Switch::Notifications,
        Switch::MediaControls,
        Switch::OtherUsers,
        Switch::Shortcuts,
        Switch::Clock,
        Switch::OwnFormats,
        Switch::AlbumArt,
        Switch::InfoPanel,
        Switch::Floating,
    ] {
        status.switches.extend(switch(each)?);
    }
    for each in [Delay::Idle, Delay::Lock] {
        status.timers.extend(timer(each)?);
    }
    for each in [
        Text::TimeFormat,
        Text::DateFormat,
        Text::TimeFont,
        Text::DateFont,
        Text::MessageFont,
    ] {
        status.looks.extend(text(each)?.map(|value| (each, value)));
    }
    let lockdown = match control::desktop() {
        Desktop::Gnome => "org.gnome.desktop.lockdown",
        _ => "org.cinnamon.desktop.lockdown",
    };
    status.forbidden = control::has_key(lockdown, "disable-lock-screen")
        && control::get(lockdown, "disable-lock-screen").is_ok_and(|value| value == "true");
    Ok(status)
}

pub fn change(change: &Change) -> Result<(), String> {
    let (setting, value) = match change {
        Change::Switch(switch, on) => (Setting::Switch(*switch), on.to_string()),
        Change::Delay(delay, seconds) => (Setting::Delay(*delay), seconds.to_string()),
        Change::Text(which, text) => (Setting::Text(*which), quote(text)),
    };
    let (schema, key) = available(setting).ok_or("This desktop does not have that setting.")?;
    control::set(schema, key, &value).map_err(|_| "The desktop did not accept the change.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_desktop_keeps_the_lock_screen_in_its_own_place() {
        let lock = Setting::Switch(Switch::Lock);
        assert_eq!(
            place(Desktop::Cinnamon, lock),
            Some(("org.cinnamon.desktop.screensaver", "lock-enabled"))
        );
        assert_eq!(
            place(Desktop::Gnome, lock),
            Some(("org.gnome.desktop.screensaver", "lock-enabled"))
        );
        assert_eq!(place(Desktop::Gnome, Setting::Text(Text::Message)), None);
        assert_eq!(place(Desktop::Other, lock), None);
    }

    #[test]
    fn a_range_says_which_delays_are_allowed() {
        assert_eq!(limits("type u\n"), Some((0, u32::MAX)));
        assert_eq!(limits("range u 5 600\n"), Some((5, 600)));
        assert_eq!(limits("range i -1 60"), Some((0, 60)));
        assert_eq!(limits("enum\n'a'\n"), None);
        assert_eq!(limits(""), None);
    }

    #[test]
    fn a_message_survives_being_written_and_read() {
        for text in ["", "Back soon", "it's \\ here", "\"quoted\"", "--help", "å"] {
            assert_eq!(
                control::unquote(&quote(text)).as_deref(),
                Some(text),
                "{text}"
            );
        }
        assert_eq!(control::unquote("\"it's\"\n").as_deref(), Some("it's"));
        assert_eq!(control::unquote("'a\\u00e9'").as_deref(), Some("aé"));
        assert_eq!(control::unquote("bare"), None);
        assert_eq!(quote("a\nb"), "'ab'");
    }
}
