//! The desktop's notification settings, or ours when the pop-ups are ours.
use crate::{control, notices};
use std::collections::HashMap;
use zbus::zvariant::Value;

const CINNAMON: &str = "org.cinnamon.desktop.notifications";
const GNOME: &str = "org.gnome.desktop.notifications";

pub use notices::{Quiet, change_quiet, problem, quiet_choices, serving};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    Shown,
    FullScreen,
    Bottom,
    Newest,
    Fade,
    LockScreen,
}

impl Switch {
    pub fn label(self) -> &'static str {
        match self {
            Self::Shown => "Show notifications",
            Self::FullScreen => "Also over full-screen apps",
            Self::Bottom => "At the bottom of the screen",
            Self::Newest => "Remove older ones from the same app",
            Self::Fade => "Fade when the pointer is over them",
            Self::LockScreen => "On the lock screen",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Shown if cinnamon() => "display-notifications",
            Self::Shown => "show-banners",
            Self::FullScreen => "fullscreen-notifications",
            Self::Bottom => "bottom-notifications",
            Self::Newest => "remove-old",
            Self::Fade => "fade-on-mouseover",
            Self::LockScreen => "show-in-lock-screen",
        }
    }
}

const SWITCHES: [Switch; 6] = [
    Switch::Shown,
    Switch::FullScreen,
    Switch::Bottom,
    Switch::Newest,
    Switch::Fade,
    Switch::LockScreen,
];

#[derive(Clone, Default)]
pub struct Values {
    pub switches: Vec<(Switch, bool)>,
    pub seconds: Option<u32>,
    pub screen: Option<String>,
}

pub enum Change {
    Switch(Switch, bool),
    Seconds(u32),
    Screen(&'static str),
}

fn cinnamon() -> bool {
    control::desktop() == control::Desktop::Cinnamon
}

fn schema() -> &'static str {
    if cinnamon() { CINNAMON } else { GNOME }
}

fn value(key: &str) -> Option<String> {
    control::has_key(schema(), key)
        .then(|| control::get(schema(), key).ok())
        .flatten()
}

pub fn read() -> Values {
    Values {
        switches: SWITCHES
            .into_iter()
            .filter_map(|switch| Some((switch, value(switch.key())? == "true")))
            .collect(),
        seconds: value("notification-duration").and_then(|text| text.parse().ok()),
        screen: value("notification-screen-display"),
    }
}

pub fn apply(change: Change) -> Result<(), String> {
    let (key, value) = match change {
        Change::Switch(switch, on) => (switch.key(), on.to_string()),
        Change::Seconds(seconds) => ("notification-duration", seconds.to_string()),
        Change::Screen(id) => ("notification-screen-display", format!("'{id}'")),
    };
    control::set(schema(), key, &value)
}

/// Goes the same way as a message from any other app.
pub fn send_test() -> Result<(), String> {
    let problem = |error: zbus::Error| {
        if control::missing(&error) {
            "Nothing on this desktop shows notifications.".to_owned()
        } else {
            format!("The test could not be sent. {error}")
        }
    };
    let bus = control::session_bus().map_err(problem)?;
    bus.call_method(
        Some("org.freedesktop.Notifications"),
        "/org/freedesktop/Notifications",
        Some("org.freedesktop.Notifications"),
        "Notify",
        &(
            "Settings",
            0_u32,
            "preferences-system-notifications",
            "This is a test",
            "Notifications from your apps look like this.",
            Vec::<&str>::new(),
            HashMap::<&str, Value<'_>>::new(),
            -1_i32,
        ),
    )
    .map(drop)
    .map_err(problem)
}
