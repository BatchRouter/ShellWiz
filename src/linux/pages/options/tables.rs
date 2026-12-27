//! Every choice, page by page. The names on the left are ours, the schema and
//! key are where Cinnamon keeps the value.
use super::{
    Action, Card, INTERNET, Kind, MODE, Need, Number, Row, TIMER, always, forget_recent_files,
    has_battery, has_lid, no_battery, preview_night_light, saves_sleep, touch, touchpad,
    touchscreen,
};
use Kind::{Choice, Corner, Font, Gesture, Members, Sound, Switch, Time, Together};

#[path = "tables/access.rs"]
mod access;
#[path = "tables/input.rs"]
mod input;
#[path = "tables/looks.rs"]
mod looks;
#[path = "tables/power.rs"]
mod power;
#[path = "tables/windows.rs"]
mod windows;
use crate::sketch::Scene;
use access::*;
use input::*;
pub use input::{CORNERS, GESTURES};
use looks::*;
use power::*;
pub use windows::works_here;
use windows::*;

const CINNAMON: &str = "org.cinnamon";
const INTERFACE: &str = "org.cinnamon.desktop.interface";
pub(super) const MOUSE: &str = "org.cinnamon.desktop.peripherals.mouse";
pub(super) const TOUCHPAD: &str = "org.cinnamon.desktop.peripherals.touchpad";
const KEYBOARD: &str = "org.cinnamon.desktop.peripherals.keyboard";
const WINDOWS: &str = "org.cinnamon.desktop.wm.preferences";
const MUFFIN: &str = "org.cinnamon.muffin";
const COLOR: &str = "org.cinnamon.settings-daemon.plugins.color";
const POWER: &str = "org.cinnamon.settings-daemon.plugins.power";
const FONTS: &str = "org.cinnamon.settings-daemon.plugins.xsettings";
const SESSION: &str = "org.cinnamon.SessionManager";
const SOUNDS: &str = "org.cinnamon.sounds";
const VOLUME: &str = "org.cinnamon.desktop.sound";
const HELPERS: &str = "org.cinnamon.desktop.a11y.applications";
const HELP_KEYS: &str = "org.cinnamon.desktop.a11y.keyboard";
const HELP_MOUSE: &str = "org.cinnamon.desktop.a11y.mouse";
const ZOOM: &str = "org.cinnamon.desktop.a11y.magnifier";
const SCREEN_KEYS: &str = "org.cinnamon.keyboard";
const TOUCHES: &str = "org.cinnamon.gestures";
const PRIVACY: &str = "org.cinnamon.desktop.privacy";
const LAUNCHER: &str = "org.cinnamon.launcher";

const ON: &[&str] = &["true"];

const fn row(title: &'static str, schema: &'static str, key: &'static str, kind: Kind) -> Row {
    Row {
        title,
        detail: "",
        schema,
        key,
        kind,
        scene: None,
        needs: None,
    }
}

const fn action(title: &'static str, action: &'static Action) -> Row {
    row(title, "", "", Kind::Button(action))
}

impl Row {
    const fn detail(mut self, detail: &'static str) -> Self {
        self.detail = detail;
        self
    }

    const fn needs(
        mut self,
        schema: &'static str,
        key: &'static str,
        values: &'static [&'static str],
    ) -> Self {
        self.needs = Some(Need {
            schema,
            key,
            values,
        });
        self
    }

    const fn drawn(mut self, scene: Scene) -> Self {
        self.scene = Some(scene);
        self
    }

    /// For rows that depend on a switch in the same place.
    const fn when(self, key: &'static str) -> Self {
        let schema = self.schema;
        self.needs(schema, key, ON)
    }
}

const fn number(min: f64, max: f64, step: f64, unit: &'static str) -> Kind {
    scaled(min, max, step, 1., unit)
}

const fn scaled(min: f64, max: f64, step: f64, factor: f64, unit: &'static str) -> Kind {
    Kind::Number(Number {
        min,
        max,
        step,
        factor,
        unit,
    })
}

const SPEED: Kind = scaled(-1., 1., 0.1, 10., "");

const fn card(title: &'static str, rows: &'static [Row]) -> Card {
    Card {
        title,
        note: "",
        rows,
        more: &[],
        only: always,
    }
}

impl Card {
    const fn more(mut self, more: &'static [Row]) -> Self {
        self.more = more;
        self
    }

    const fn only(mut self, only: fn() -> bool) -> Self {
        self.only = only;
        self
    }

    const fn note(mut self, note: &'static str) -> Self {
        self.note = note;
        self
    }
}

pub fn cards(id: &str) -> &'static [Card] {
    match id {
        "access" => ACCESS,
        "clock" => CLOCK,
        "display" => DISPLAY,
        "fonts" => FONT_PAGE,
        "gestures" => GESTURE_PAGE,
        "keyboard" => TYPING,
        "mouse" => POINTING,
        "multitasking" => WINDOW_PAGE,
        "notifications" => SIGNS,
        "power" => POWER_PAGE,
        "privacy" => PRIVACY_PAGE,
        "shell" => SHELL,
        "sound" => SOUND_PAGE,
        "themes" => LOOKS,
        _ => &[],
    }
}

const TEXT_SIZE: Row = row(
    "Text size",
    INTERFACE,
    "text-scaling-factor",
    scaled(0.5, 3., 0.05, 100., " %"),
);
