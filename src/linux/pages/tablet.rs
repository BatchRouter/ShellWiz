//! The tablets the kernel sees, and the desktop's settings for them.
use super::super::hardware::native as hardware;
use super::devices::{self, Tablet};
use super::view::CURVES;
use super::{Change, Found, Settings, area};
use crate::control::{self, Desktop};
use std::collections::HashMap;

const NONE: &str = "This desktop has no settings for drawing tablets.";

pub fn tablets() -> Vec<Tablet> {
    devices::tablets(&hardware::text(hardware::at("proc/bus/input/devices")))
}

/// The settings of the running desktop first.
fn desktops() -> [&'static str; 2] {
    match control::desktop() {
        Desktop::Gnome => ["gnome", "cinnamon"],
        _ => ["cinnamon", "gnome"],
    }
}

/// Schema and place of the settings of a tablet, a button or a pen.
fn tablet_key(desktop: &str, id: &str) -> String {
    format!(
        "org.{desktop}.desktop.peripherals.tablet:/org/{desktop}/desktop/peripherals/tablets/{id}/"
    )
}

fn pen_key(desktop: &str, id: &str) -> String {
    format!(
        "org.{desktop}.desktop.peripherals.tablet.stylus:/org/{desktop}/desktop/peripherals/stylus/default-{id}/"
    )
}

fn pad_key(desktop: &str, id: &str, button: usize) -> String {
    let letter = char::from(b'A' + button.min(25) as u8);
    format!(
        "org.{desktop}.desktop.peripherals.tablet.pad-button:/org/{desktop}/desktop/peripherals/tablets/{id}/button{letter}/"
    )
}

fn desktop_for(id: &str) -> Option<&'static str> {
    desktops()
        .into_iter()
        .find(|desktop| control::get(&tablet_key(desktop, id), "area").is_ok())
}

/// The keys of one place, by their names alone.
fn values(place: &str) -> HashMap<String, String> {
    control::all(place)
        .into_iter()
        .filter_map(|(key, value)| Some((key.rsplit(' ').next()?.to_owned(), value)))
        .collect()
}

fn settings(tablet: Tablet) -> Option<Settings> {
    let id = &tablet.id;
    let desktop = desktop_for(id)?;
    let main = values(&tablet_key(desktop, id));
    let pen = values(&pen_key(desktop, id));
    let text = |values: &HashMap<String, String>, key: &str| {
        values
            .get(key)
            .map(|value| value.trim_matches('\'').to_owned())
            .unwrap_or_default()
    };
    let output = main
        .get("output")
        .map(|value| control::strings(value))
        .unwrap_or_default();
    let pads = (0..tablet.buttons)
        .map(|button| {
            let values = values(&pad_key(desktop, id, button));
            (text(&values, "action"), text(&values, "keybinding"))
        })
        .collect();
    Some(Settings {
        area: area::parse(main.get("area").map_or("", String::as_str)),
        left_handed: text(&main, "left-handed") == "true",
        keep_shape: text(&main, "keep-aspect") == "true",
        output: output.try_into().unwrap_or_default(),
        pen: [
            text(&pen, "button-action"),
            text(&pen, "secondary-button-action"),
        ],
        pressure: text(&pen, "pressure-curve"),
        pads,
        tablet,
    })
}

pub fn read() -> Result<Found, String> {
    let tablets = tablets();
    let count = tablets.len();
    let tablets: Vec<_> = tablets.into_iter().filter_map(settings).collect();
    if count > 0 && tablets.is_empty() {
        return Err(NONE.into());
    }
    let screens = hardware::edid::connected()
        .into_iter()
        // One that sends no description cannot be named in the settings.
        .filter(|screen| !screen.id[0].is_empty())
        .map(|screen| (screen.name, screen.id))
        .collect();
    Ok(Found { tablets, screens })
}

pub fn run(id: &str, change: Change) -> Result<(), String> {
    let desktop = desktop_for(id).ok_or(NONE)?;
    let main = tablet_key(desktop, id);
    let pen = pen_key(desktop, id);
    let set = |schema: &str, key: &str, value: &str| {
        control::set(schema, key, value).map_err(|_| "The tablet setting was not saved.".to_owned())
    };
    match change {
        Change::Area(edges) => set(&main, "area", &area::print(edges)),
        Change::LeftHanded(on) => set(&main, "left-handed", &on.to_string()),
        Change::KeepShape(on) => set(&main, "keep-aspect", &on.to_string()),
        Change::Output(output) => set(&main, "output", &control::list(&output)),
        Change::Pen(button, action) => {
            let key = ["button-action", "secondary-button-action"][button.min(1)];
            set(&pen, key, action)
        }
        Change::Pressure(step) => set(&pen, "pressure-curve", CURVES[step.min(CURVES.len() - 1)]),
        Change::Pad(button, action, keys) => {
            let pad = pad_key(desktop, id, button);
            set(&pad, "keybinding", &control::text(keys))?;
            set(&pad, "action", action)
        }
    }
}
