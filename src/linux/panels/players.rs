//! Players on the session bus, through the media player interface.
use super::{Command, Player};
use crate::control::{self, Properties};
use std::collections::HashMap;
use zbus::blocking::Connection;
use zbus::zvariant::OwnedValue;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const APP: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// More would not fit on the panel, and each one costs time to ask.
const MOST: usize = 4;
/// Players can put anything here.
const LONGEST: usize = 200;

fn names(bus: &Connection) -> zbus::Result<Vec<String>> {
    let mut names: Vec<String> = bus
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "ListNames",
            &(),
        )?
        .body()
        .deserialize()?;
    names.retain(|name| name.starts_with(PREFIX));
    names.sort();
    names.truncate(MOST);
    Ok(names)
}

pub fn read() -> Vec<Player> {
    let Ok(bus) = control::session_bus() else {
        return Vec::new();
    };
    names(&bus)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|name| {
            let values = control::properties(&bus, &name, PATH, PLAYER).ok()?;
            let app = control::properties(&bus, &name, PATH, APP).ok();
            let root = |key| app.as_ref().and_then(|app| text(app.get(key)?));
            let mut found = player(name, root("Identity"), &values);
            found.desktop = root("DesktopEntry").unwrap_or_default();
            Some(found)
        })
        .collect()
}

fn text(value: &OwnedValue) -> Option<String> {
    value.downcast_ref::<String>().ok().map(cut)
}

fn cut(text: String) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(LONGEST)
        .collect()
}

/// Players disagree on the kind of number.
fn number(value: &OwnedValue) -> Option<i64> {
    value
        .downcast_ref::<i64>()
        .ok()
        .or_else(|| value.downcast_ref::<u64>().ok()?.try_into().ok())
}

fn player(id: String, app: Option<String>, values: &Properties) -> Player {
    let data: HashMap<String, OwnedValue> = values
        .get("Metadata")
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| value.try_into().ok())
        .unwrap_or_default();
    let artists = data
        .get("xesam:artist")
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| Vec::<String>::try_from(value).ok())
        .unwrap_or_default();
    let yes = |name: &str| {
        values
            .get(name)
            .and_then(|value| value.downcast_ref::<bool>().ok())
            .unwrap_or(false)
    };
    let playing = values.get("PlaybackStatus").and_then(text).as_deref() == Some("Playing");
    Player {
        app: app.unwrap_or_else(|| cut(id.trim_start_matches(PREFIX).to_owned())),
        desktop: String::new(),
        title: data.get("xesam:title").and_then(text).unwrap_or_default(),
        artist: cut(artists.join(", ")),
        art: data
            .get("mpris:artUrl")
            .and_then(|value| value.downcast_ref::<String>().ok()),
        playing,
        position: values.get("Position").and_then(number),
        length: data.get("mpris:length").and_then(number),
        previous: yes("CanGoPrevious"),
        toggle: yes(if playing { "CanPause" } else { "CanPlay" }),
        next: yes("CanGoNext"),
        id,
    }
}

pub fn press(id: &str, command: Command) -> Result<(), ()> {
    let method = match command {
        Command::Previous => "Previous",
        Command::Toggle => "PlayPause",
        Command::Next => "Next",
    };
    control::session_bus()
        .and_then(|bus| {
            bus.call_method(Some(id), PATH, Some(PLAYER), method, &())
                .map(drop)
        })
        .map_err(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::Value;

    fn value(value: impl Into<Value<'static>>) -> OwnedValue {
        value.into().try_to_owned().unwrap()
    }

    #[test]
    fn a_player_is_read_from_what_it_says() {
        let data = HashMap::from([
            ("xesam:title".to_owned(), value("A\nsong")),
            (
                "xesam:artist".to_owned(),
                value(vec!["One".to_owned(), "Two".to_owned()]),
            ),
            ("mpris:length".to_owned(), value(90_000_000_u64)),
        ]);
        let values = Properties::from([
            ("Metadata".to_owned(), value(data)),
            ("PlaybackStatus".to_owned(), value("Playing")),
            ("CanPause".to_owned(), value(true)),
        ]);
        let found = player(format!("{PREFIX}example"), None, &values);
        assert_eq!(found.app, "example");
        assert_eq!(found.title, "A song");
        assert_eq!(found.artist, "One, Two");
        assert_eq!(found.length, Some(90_000_000));
        assert!(found.playing && found.toggle && !found.next);
    }
}
