//! The display service of the window manager, and the brightness keys' service.
//! Cinnamon and GNOME offer the same calls under their own names.
use crate::{
    control,
    pages::keep::{self, Undo},
};
#[path = "monitors/backlight.rs"]
mod backlight;
use std::{collections::HashMap, time::Duration};
use zbus::blocking::{Connection, connection::Builder};
use zbus::zvariant::{OwnedValue, Value};

const DISPLAYS: [(&str, &str); 2] = [
    (
        "org.cinnamon.Muffin.DisplayConfig",
        "/org/cinnamon/Muffin/DisplayConfig",
    ),
    (
        "org.gnome.Mutter.DisplayConfig",
        "/org/gnome/Mutter/DisplayConfig",
    ),
];
const POWER: [(&str, &str); 2] = [
    (
        "org.cinnamon.SettingsDaemon.Power",
        "/org/cinnamon/SettingsDaemon/Power",
    ),
    (
        "org.gnome.SettingsDaemon.Power",
        "/org/gnome/SettingsDaemon/Power",
    ),
];
/// A real mode change blanks the screens for a while before the answer comes.
const APPLY_LIMIT: Duration = Duration::from_secs(10);
/// The method for a layout to be saved. The desktop asks the person first and
/// goes back by itself without a yes, also when this window is gone.
const PERSISTENT: u32 = 2;

/// Connector, maker, product and serial number.
pub type Ids = (String, String, String, String);
type Values = HashMap<String, OwnedValue>;
type RawMode = (String, i32, i32, f64, f64, Vec<f64>, Values);
type RawMonitor = (Ids, Vec<RawMode>, Values);
type RawLogical = (i32, i32, f64, u32, bool, Vec<Ids>, Values);
type RawState = (u32, Vec<RawMonitor>, Vec<RawLogical>, Values);

#[derive(Clone, Debug, PartialEq)]
pub struct Mode {
    pub id: String,
    pub width: i32,
    pub height: i32,
    pub refresh: f64,
    pub scales: Vec<f64>,
    pub preferred: bool,
    pub current: bool,
    pub interlaced: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Monitor {
    pub ids: Ids,
    pub name: String,
    pub builtin: bool,
    pub modes: Vec<Mode>,
    /// `None` when the display cannot be adjusted for a TV.
    pub underscan: Option<bool>,
    /// Sent back unchanged, or the system would reset them.
    pub color_mode: Option<u32>,
    pub rgb_range: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Logical {
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: u32,
    pub primary: bool,
    pub monitors: Vec<Ids>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub monitors: Vec<Monitor>,
    pub logical: Vec<Logical>,
    /// Positions count scaled points and not the panel's own pixels.
    pub scaled_positions: bool,
    /// All displays must have the same scale.
    pub one_scale: bool,
    pub can_mirror: bool,
    /// Sent back when the service lets it be chosen.
    pub layout_mode: Option<u32>,
    /// The layout is new, and we have to ask whether it stays.
    pub trial: bool,
}

/// One area of the desktop and the displays that show it.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub x: i32,
    pub y: i32,
    pub scale: f64,
    pub transform: u32,
    pub primary: bool,
    pub outputs: Vec<Output>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Output {
    pub ids: Ids,
    pub mode: String,
    pub underscan: Option<bool>,
    pub color_mode: Option<u32>,
    pub rgb_range: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub groups: Vec<Group>,
    pub layout_mode: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// This desktop has no such service.
    Missing,
    Failed(String),
}

fn names() -> Vec<(String, &'static str)> {
    // Test builds can talk to a pretend service beside the real one.
    #[cfg(debug_assertions)]
    if let Ok(name) = std::env::var("SHELLWIZ_DISPLAY_BUS") {
        return vec![(name, DISPLAYS[0].1)];
    }
    DISPLAYS
        .iter()
        .map(|(name, path)| ((*name).to_owned(), *path))
        .collect()
}

/// The interface has the name of the real service even on a test bus name.
fn interface(path: &str) -> &'static str {
    DISPLAYS
        .iter()
        .find(|(_, known)| *known == path)
        .map_or(DISPLAYS[0].0, |(name, _)| name)
}

struct Found {
    name: String,
    path: &'static str,
    serial: u32,
    state: State,
}

fn find(bus: &Connection) -> Result<Found, Problem> {
    for (name, path) in names() {
        let reply = bus.call_method(
            Some(name.as_str()),
            path,
            Some(interface(path)),
            "GetCurrentState",
            &(),
        );
        match reply.and_then(|reply| reply.body().deserialize::<RawState>()) {
            Ok(raw) => {
                let serial = raw.0;
                return Ok(Found {
                    name,
                    path,
                    serial,
                    state: parse(raw),
                });
            }
            Err(error) if control::missing(&error) => {}
            Err(error) => return Err(Problem::Failed(error.to_string())),
        }
    }
    Err(Problem::Missing)
}

/// With our own window manager.
#[path = "monitors/own.rs"]
mod own;

/// Ends the trial of a new layout.
fn answer(on: bool) -> Result<(), String> {
    let ours = crate::wm::ours::get().ok_or("The window manager is gone.")?;
    ours.ask(&crate::wm::ours::Ask::KeepDisplays { on })
}

/// Asks about the layout that was just applied. Other desktops have a question
/// of their own, so only our window manager needs ours.
pub fn confirm() {
    if crate::wm::ours::get().is_some() {
        keep::start(
            Undo::new(
                "displays",
                "The old display layout could not be put back.",
                || answer(false),
            )
            .and_keep(|| answer(true)),
        );
    }
}

pub fn read() -> Result<State, Problem> {
    if let Some(ours) = crate::wm::ours::get() {
        let (all, trial) = ours.plugged().ok_or(Problem::Missing)?;
        return Ok(own::state(&all, trial));
    }
    let bus = control::session_bus().map_err(|_| Problem::Missing)?;
    find(&bus).map(|found| found.state)
}

/// Asks for the newest serial number first, and again when it went out of date
/// in between.
pub fn apply(plan: &Plan) -> Result<(), String> {
    if let Some(ours) = crate::wm::ours::get() {
        return ours.arrange(own::wanted(plan)?);
    }
    let bus = Builder::session()
        .and_then(|builder| builder.method_timeout(APPLY_LIMIT).build())
        .map_err(|error| error.to_string())?;
    let mut attempts = 0;
    loop {
        let found = find(&bus).map_err(|problem| match problem {
            Problem::Missing => "The display service is gone.".to_owned(),
            Problem::Failed(error) => error,
        })?;
        if !connected(plan, &found.state) {
            return Err("The displays changed.".into());
        }
        let result = bus.call_method(
            Some(found.name.as_str()),
            found.path,
            Some(interface(found.path)),
            "ApplyMonitorsConfig",
            &(found.serial, PERSISTENT, wire(plan), properties(plan)),
        );
        attempts += 1;
        match result {
            Ok(_) => return Ok(()),
            Err(error) if attempts < 3 && outdated(&error) => {}
            Err(zbus::Error::MethodError(_, Some(detail), _)) => return Err(detail),
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// The service reports an old serial number as "stale information".
fn outdated(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(_, Some(detail), _) if detail.contains("stale"))
}

/// Whether every display of the plan is still the one that is plugged in.
fn connected(plan: &Plan, state: &State) -> bool {
    plan.groups
        .iter()
        .flat_map(|group| &group.outputs)
        .all(|output| {
            state
                .monitors
                .iter()
                .any(|monitor| monitor.ids == output.ids)
        })
}

type WireOutput<'a> = (&'a str, &'a str, HashMap<&'static str, Value<'a>>);
type WireGroup<'a> = (i32, i32, f64, u32, bool, Vec<WireOutput<'a>>);

fn wire(plan: &Plan) -> Vec<WireGroup<'_>> {
    plan.groups
        .iter()
        .map(|group| {
            let outputs = group
                .outputs
                .iter()
                .map(|output| {
                    let mut values = HashMap::new();
                    if let Some(on) = output.underscan {
                        values.insert("underscanning", Value::from(on));
                    }
                    if let Some(mode) = output.color_mode {
                        values.insert("color-mode", Value::from(mode));
                    }
                    if let Some(range) = output.rgb_range {
                        values.insert("rgb-range", Value::from(range));
                    }
                    (output.ids.0.as_str(), output.mode.as_str(), values)
                })
                .collect();
            (
                group.x,
                group.y,
                group.scale,
                group.transform,
                group.primary,
                outputs,
            )
        })
        .collect()
}

fn properties(plan: &Plan) -> HashMap<&'static str, Value<'static>> {
    plan.layout_mode
        .map(|mode| ("layout-mode", Value::from(mode)))
        .into_iter()
        .collect()
}

fn value<'a, T>(values: &'a Values, name: &str) -> Option<T>
where
    T: TryFrom<&'a Value<'a>>,
    T::Error: Into<zbus::zvariant::Error>,
{
    values.get(name)?.downcast_ref::<T>().ok()
}

fn parse((_, monitors, logical, values): RawState) -> State {
    let layout = value::<u32>(&values, "layout-mode");
    let changes_layout =
        value::<bool>(&values, "supports-changing-layout-mode").unwrap_or_default();
    State {
        monitors: monitors.into_iter().filter_map(monitor).collect(),
        logical: logical
            .into_iter()
            .map(|(x, y, scale, transform, primary, monitors, _)| Logical {
                x,
                y,
                scale,
                transform,
                primary,
                monitors,
            })
            .collect(),
        scaled_positions: layout == Some(1),
        one_scale: value::<bool>(&values, "global-scale-required").unwrap_or_default(),
        can_mirror: value::<bool>(&values, "supports-mirroring").unwrap_or(true),
        layout_mode: layout.filter(|_| changes_layout),
        trial: false,
    }
}

/// A display without any mode cannot be set up.
fn monitor((ids, modes, values): RawMonitor) -> Option<Monitor> {
    if modes.is_empty() {
        return None;
    }
    let name = value::<String>(&values, "display-name")
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| ids.0.clone());
    Some(Monitor {
        name,
        builtin: value::<bool>(&values, "is-builtin").unwrap_or_default(),
        modes: modes
            .into_iter()
            .map(|(id, width, height, refresh, _, scales, values)| {
                let flag = |name| value::<bool>(&values, name).unwrap_or_default();
                Mode {
                    id,
                    width,
                    height,
                    refresh,
                    scales,
                    preferred: flag("is-preferred"),
                    current: flag("is-current"),
                    interlaced: flag("is-interlaced"),
                }
            })
            .collect(),
        underscan: value(&values, "is-underscanning"),
        color_mode: value(&values, "color-mode"),
        rgb_range: value(&values, "rgb-range"),
        ids,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Screen,
    Keyboard,
}

impl Light {
    fn interface(self, service: &str) -> String {
        let part = match self {
            Self::Screen => "Screen",
            Self::Keyboard => "Keyboard",
        };
        format!("{service}.{part}")
    }
}

/// Percent. `None` when this computer or desktop cannot set it.
pub fn brightness(light: Light) -> Option<u8> {
    let bus = control::session_bus().ok()?;
    let [cinnamon, gnome] = POWER;
    let asked = bus.call_method(
        Some(cinnamon.0),
        cinnamon.1,
        Some(light.interface(cinnamon.0).as_str()),
        "GetPercentage",
        &(),
    );
    if let Ok(reply) = asked {
        return reply.body().deserialize::<u32>().ok().map(percent);
    }
    let values = match control::properties(&bus, gnome.0, gnome.1, &light.interface(gnome.0)) {
        Ok(values) => values,
        Err(error) if control::missing(&error) => return backlight::read(light),
        Err(_) => return None,
    };
    // GNOME says -1 when there is no such light.
    u32::try_from(value::<i32>(&values, "Brightness")?)
        .ok()
        .map(percent)
}

fn percent(value: u32) -> u8 {
    value.min(100) as u8
}

pub fn set_brightness(light: Light, level: u8) -> Result<(), String> {
    let bus = control::session_bus().map_err(|error| error.to_string())?;
    let [cinnamon, gnome] = POWER;
    let set = bus.call_method(
        Some(cinnamon.0),
        cinnamon.1,
        Some(light.interface(cinnamon.0).as_str()),
        "SetPercentage",
        &(u32::from(level),),
    );
    let set = match set {
        Err(error) if control::missing(&error) => bus.call_method(
            Some(gnome.0),
            gnome.1,
            Some("org.freedesktop.DBus.Properties"),
            "Set",
            &(
                light.interface(gnome.0),
                "Brightness",
                Value::from(i32::from(level)),
            ),
        ),
        set => set,
    };
    match set {
        Err(error) if control::missing(&error) => backlight::set(light, level),
        set => set.map(drop).map_err(|error| control::refused(&error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: &[(&str, Value<'static>)]) -> Values {
        pairs
            .iter()
            .map(|(name, value)| {
                let value = OwnedValue::try_from(value.try_clone().unwrap()).unwrap();
                ((*name).to_owned(), value)
            })
            .collect()
    }

    #[test]
    fn the_service_answer_becomes_a_state() {
        let ids: Ids = ("DP-1".into(), "ABC".into(), "Panel".into(), "1".into());
        let mode: RawMode = (
            "800x600@60".into(),
            800,
            600,
            60.,
            1.,
            vec![1., 2.],
            values(&[("is-current", true.into()), ("is-preferred", true.into())]),
        );
        let state = parse((
            7,
            vec![
                (
                    ids.clone(),
                    vec![mode],
                    values(&[
                        ("display-name", "Desk screen".into()),
                        ("is-underscanning", false.into()),
                    ]),
                ),
                (
                    ("DP-2".into(), "".into(), "".into(), "".into()),
                    vec![],
                    values(&[]),
                ),
            ],
            vec![(0, 0, 2., 1, true, vec![ids.clone()], values(&[]))],
            values(&[
                ("layout-mode", 1u32.into()),
                ("global-scale-required", true.into()),
            ]),
        ));
        assert_eq!(state.monitors.len(), 1);
        let monitor = &state.monitors[0];
        assert_eq!(
            (monitor.name.as_str(), monitor.underscan),
            ("Desk screen", Some(false))
        );
        assert!(monitor.modes[0].current && monitor.modes[0].preferred);
        assert!(!monitor.modes[0].interlaced);
        assert!(state.scaled_positions && state.one_scale && state.can_mirror);
        // The layout mode is only sent back when it can be chosen.
        assert_eq!(state.layout_mode, None);
        assert_eq!(state.logical[0].monitors, [ids]);
        assert_eq!(state.logical[0].transform, 1);
    }

    #[test]
    fn a_plan_names_the_connector_and_keeps_what_the_display_offers() {
        let output = |underscan| Output {
            ids: ("DP-1".into(), "A".into(), "B".into(), "C".into()),
            mode: "m".into(),
            underscan,
            color_mode: None,
            rgb_range: None,
        };
        let plan = Plan {
            groups: vec![Group {
                x: 0,
                y: 0,
                scale: 1.,
                transform: 0,
                primary: true,
                outputs: vec![output(Some(true)), output(None)],
            }],
            layout_mode: Some(2),
        };
        let groups = wire(&plan);
        assert_eq!(groups[0].5[0].0, "DP-1");
        assert_eq!(groups[0].5[0].2["underscanning"], Value::from(true));
        assert!(groups[0].5[1].2.is_empty());
        assert_eq!(properties(&plan)["layout-mode"], Value::from(2u32));
        assert!(!connected(&plan, &State::default()));
    }
}
