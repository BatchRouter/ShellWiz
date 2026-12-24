//! Choices the desktop keeps as plain values. `tables` lists them page by page.
#[path = "options/tables.rs"]
mod tables;

use crate::{
    control::{self, Desktop},
    power::{self, Source, Timeout},
};
use std::{collections::HashMap, path::Path, time::Duration};

pub struct Card {
    pub title: &'static str,
    /// Shown below the title, for what the rows cannot say.
    pub note: &'static str,
    pub rows: &'static [Row],
    /// Rare choices, closed until someone wants them.
    pub more: &'static [Row],
    /// Whether this computer has what the card is about.
    only: fn() -> bool,
}

#[derive(Clone, Copy)]
pub struct Row {
    pub title: &'static str,
    pub detail: &'static str,
    schema: &'static str,
    pub key: &'static str,
    pub kind: Kind,
    needs: Option<Need>,
}

/// A row only matters while another choice has one of these values.
#[derive(Clone, Copy)]
struct Need {
    schema: &'static str,
    key: &'static str,
    values: &'static [&'static str],
}

#[derive(Clone, Copy)]
pub enum Kind {
    Switch,
    Number(Number),
    /// Values as they are stored, and what to call them.
    Choice(&'static [(&'static str, &'static str)]),
    /// One choice that is kept in several keys of the same schema.
    Together(&'static [(&'static str, &'static [(&'static str, &'static str)])]),
    /// Hours since midnight.
    Time,
    Font,
    /// A sound file, and the key that turns it on.
    Sound(Option<&'static str>),
    /// One corner of the screen, by its place in the list.
    Corner(usize),
    Gesture,
    /// An area for trying the double-click time.
    DoubleClick,
    Button(&'static Action),
}

#[derive(Clone, Copy)]
pub struct Number {
    pub min: f64,
    pub max: f64,
    pub step: f64,
    /// The shown number is the stored one times this.
    pub factor: f64,
    pub unit: &'static str,
}

pub struct Action {
    pub label: &'static str,
    /// The question before something is lost.
    pub ask: &'static str,
    pub run: fn() -> Result<(), String>,
}

/// One value to store. `value` is written the way `gsettings` prints it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    schema: String,
    key: &'static str,
    value: String,
}

/// What a page shows on this computer.
#[derive(Clone, Default)]
pub struct Page {
    pub cards: Vec<Shown>,
    values: HashMap<String, String>,
    /// Choices this computer cannot do.
    missing: Vec<&'static str>,
}

#[derive(Clone)]
pub struct Shown {
    pub card: &'static Card,
    pub rows: Vec<Row>,
    pub more: Vec<Row>,
}

/// These are not in the desktop's settings but in a service.
const TIMER: &str = "timer";
const MODE: &str = "mode";
const INTERNET: &str = "internet";

pub fn has(id: &str) -> bool {
    !tables::cards(id).is_empty()
}

/// Reads a page. Takes a moment, so call it from a job.
pub fn read(id: &str) -> Page {
    let desktop = control::desktop();
    let cards: Vec<_> = tables::cards(id)
        .iter()
        .filter(|card| (card.only)())
        .collect();
    let mut values = HashMap::new();
    let mut seen = Vec::new();
    let rows = cards
        .iter()
        .flat_map(|card| card.rows.iter().chain(card.more));
    for row in rows {
        for schema in [Some(row.schema), row.needs.map(|need| need.schema)]
            .into_iter()
            .flatten()
        {
            if seen.contains(&schema) {
                continue;
            }
            seen.push(schema);
            match schema {
                "" => {}
                TIMER => values.extend(timers()),
                MODE => values.extend(mode().map(|mode| (name(MODE, "active"), mode))),
                INTERNET => values.extend(internet().map(|on| (name(INTERNET, "check"), on))),
                schema => {
                    if let Some(schema) = here(schema, desktop) {
                        values.extend(control::all(&schema));
                    }
                }
            }
        }
    }
    let mut page = Page {
        cards: Vec::new(),
        values,
        missing: missing(),
    };
    for card in cards {
        let shown = |rows: &'static [Row]| {
            rows.iter()
                .filter(|row| row.schema.is_empty() || page.printed(row, row.key).is_some())
                .copied()
                .collect::<Vec<_>>()
        };
        let (rows, more) = (shown(card.rows), shown(card.more));
        // A button alone says nothing.
        if rows.iter().chain(&more).any(|row| !row.schema.is_empty()) {
            page.cards.push(Shown { card, rows, more });
        }
    }
    page
}

/// GNOME keeps most of the same choices under its own names.
fn here(schema: &str, desktop: Desktop) -> Option<String> {
    match desktop {
        Desktop::Cinnamon => Some(schema.to_owned()),
        // The shell of GNOME has other choices than the one of Cinnamon.
        Desktop::Gnome if schema == "org.cinnamon" => None,
        Desktop::Gnome => Some(
            if let Some(rest) = schema.strip_prefix("org.cinnamon.muffin") {
                format!("org.gnome.mutter{rest}")
            } else {
                schema.replacen("org.cinnamon.", "org.gnome.", 1)
            },
        ),
        Desktop::Kde | Desktop::Other => None,
    }
}

fn name(schema: &str, key: &str) -> String {
    format!("{schema} {key}")
}

impl Row {
    fn schema(&self) -> String {
        if matches!(self.schema, TIMER | MODE | INTERNET) {
            return self.schema.to_owned();
        }
        here(self.schema, control::desktop()).unwrap_or_default()
    }

    /// Which row this is, among all of them.
    pub fn id(&self) -> (&'static str, &'static str, &'static str) {
        (self.schema, self.key, self.title)
    }
}

impl Page {
    fn printed(&self, row: &Row, key: &str) -> Option<&str> {
        self.values
            .get(&name(&row.schema(), key))
            .map(String::as_str)
    }

    /// Whether the row makes a difference with the other choices as they are.
    pub fn matters(&self, row: &Row) -> bool {
        row.needs.is_none_or(|need| {
            here(need.schema, control::desktop())
                .and_then(|schema| self.values.get(&name(&schema, need.key)))
                .is_some_and(|printed| need.values.contains(&plain(printed).as_str()))
        })
    }

    pub fn can(&self, value: &str) -> bool {
        !self.missing.contains(&value)
    }

    pub fn text(&self, row: &Row) -> String {
        self.printed(row, row.key).map(plain).unwrap_or_default()
    }

    pub fn on(&self, row: &Row, key: &str) -> bool {
        self.printed(row, key) == Some("true")
    }

    pub fn number(&self, row: &Row) -> Option<f64> {
        self.text(row).parse().ok()
    }

    /// Whether the keys behind a choice hold these values now.
    pub fn holds(&self, row: &Row, values: &[(&str, &str)]) -> bool {
        values
            .iter()
            .all(|(key, value)| self.printed(row, key).map(plain).as_deref() == Some(value))
    }

    pub fn corner(&self, row: &Row, index: usize) -> Corner {
        let list = control::strings(self.printed(row, row.key).unwrap_or_default());
        Corner::parse(list.get(index).map_or("", String::as_str))
    }

    /// Notes the new value here and returns what has to be stored.
    pub fn change(&mut self, row: &Row, key: &'static str, value: &str) -> Option<Change> {
        let old = self.printed(row, key)?;
        let value = if old.starts_with(['\'', '"']) {
            control::text(value)
        } else {
            value.to_owned()
        };
        self.values.insert(name(&row.schema(), key), value.clone());
        Some(Change {
            schema: row.schema(),
            key,
            value,
        })
    }

    pub fn set_corner(&mut self, row: &Row, index: usize, corner: &Corner) -> Option<Change> {
        let mut list = control::strings(self.printed(row, row.key)?);
        if list.len() < 4 {
            list.resize(4, String::new());
        }
        list[index] = corner.stored();
        self.change(row, row.key, &control::list(&list))
    }
}

/// The value without its type and quotes.
fn plain(printed: &str) -> String {
    control::unquote(printed).unwrap_or_else(|| {
        printed
            .strip_prefix("uint32 ")
            .unwrap_or(printed)
            .to_owned()
    })
}

/// Stores changes in order. The first one that fails ends it.
pub fn store(changes: Vec<Change>) -> Result<(), String> {
    for change in changes {
        match change.schema.as_str() {
            TIMER => {
                let (source, timeout) = timer(change.key).ok_or("There is no such timer.")?;
                let seconds = change.value.parse().map_err(|_| "This is not a time.")?;
                power::set_timer(source, timeout, seconds)?;
            }
            MODE => power::write_mode(&change.value)?,
            INTERNET => check_internet(change.value == "true")?,
            schema => control::set(schema, change.key, &change.value)?,
        }
    }
    Ok(())
}

/// Puts everything on a page back to what the desktop came with.
pub fn reset(id: &str) -> Result<(), String> {
    let page = read(id);
    let mut done = Vec::new();
    for shown in &page.cards {
        for row in shown.rows.iter().chain(&shown.more) {
            if matches!(row.schema, "" | TIMER | MODE | INTERNET) {
                continue;
            }
            let mut keys = vec![row.key];
            match row.kind {
                Kind::Together(choices) => {
                    keys.extend(choices.iter().flat_map(|(_, keys)| *keys).map(|key| key.0));
                }
                Kind::Sound(Some(switch)) => keys.push(switch),
                _ => {}
            }
            for key in keys {
                let place = name(&row.schema(), key);
                if !done.contains(&place) {
                    control::reset(&row.schema(), key)?;
                    done.push(place);
                }
            }
        }
    }
    Ok(())
}

const TIMERS: [(&str, Source, Timeout); 4] = [
    ("screen-ac", Source::PluggedIn, Timeout::Screen),
    ("sleep-ac", Source::PluggedIn, Timeout::Sleep),
    ("screen-battery", Source::Battery, Timeout::Screen),
    ("sleep-battery", Source::Battery, Timeout::Sleep),
];

fn timer(key: &str) -> Option<(Source, Timeout)> {
    TIMERS
        .iter()
        .find(|(name, ..)| *name == key)
        .map(|&(_, source, timeout)| (source, timeout))
}

fn timers() -> Vec<(String, String)> {
    TIMERS
        .iter()
        .filter_map(|&(key, source, timeout)| {
            let seconds = power::read_timer(source, timeout).ok()?;
            Some((name(TIMER, key), seconds.to_string()))
        })
        .collect()
}

fn mode() -> Option<String> {
    power::read_mode().ok()
}

/// What the system says it cannot do, so no choice leads nowhere.
fn missing() -> Vec<&'static str> {
    let mut missing = Vec::new();
    if !power::allows("CanHibernate") {
        missing.push("hibernate");
    }
    if !power::has_performance() {
        missing.push("performance");
    }
    missing
}

fn always() -> bool {
    true
}

fn has_battery() -> bool {
    control::battery().is_some()
}

fn no_battery() -> bool {
    !has_battery()
}

fn has_lid() -> bool {
    power::lid()
}

/// Whether sleep can also save to the disk.
fn saves_sleep() -> bool {
    power::allows("CanHybridSleep") || power::allows("CanSuspendThenHibernate")
}

fn touchpad() -> bool {
    input_devices(|properties, absolute| properties & 1 != 0 && absolute)
}

fn touchscreen() -> bool {
    input_devices(|properties, absolute| properties & 2 != 0 && absolute)
}

fn touch() -> bool {
    touchpad() || touchscreen()
}

fn input_devices(wanted: fn(u64, bool) -> bool) -> bool {
    std::fs::read_to_string("/proc/bus/input/devices")
        .is_ok_and(|devices| any_device(&devices, wanted))
}

/// Looks at the properties of each device and whether it reports positions.
fn any_device(devices: &str, wanted: fn(u64, bool) -> bool) -> bool {
    devices.split("\n\n").any(|device| {
        let field = |name: &str| {
            device
                .lines()
                .find_map(|line| line.strip_prefix("B: ")?.strip_prefix(name))
        };
        let properties = field("PROP=")
            .and_then(|bits| u64::from_str_radix(bits.trim(), 16).ok())
            .unwrap_or(0);
        wanted(properties, field("ABS=").is_some())
    })
}

/// One corner of the screen: what it does, and whether and when.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Corner {
    pub action: String,
    pub on: bool,
    pub delay: u32,
}

impl Corner {
    /// Reads `action:enabled:delay`. A command may hold colons itself.
    fn parse(stored: &str) -> Self {
        let mut parts = stored.rsplitn(3, ':');
        let delay = parts.next().and_then(|delay| delay.parse().ok());
        let on = parts.next() == Some("true");
        let action = parts.next().unwrap_or_default().to_owned();
        Self {
            action,
            on,
            delay: delay.unwrap_or(0),
        }
    }

    fn stored(&self) -> String {
        format!("{}:{}:{}", self.action, self.on, self.delay)
    }
}

pub use tables::{CORNERS, GESTURES};

/// What a movement of the fingers does: an action, sometimes with a command
/// or an amount, and when it starts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gesture {
    pub action: String,
    pub extra: String,
    pub at_start: bool,
}

pub const COMMAND: &str = "EXEC";

impl Gesture {
    pub fn parse(stored: &str) -> Self {
        let (rest, phase) = stored.rsplit_once("::").unwrap_or((stored, "end"));
        let (action, extra) = rest.split_once("::").unwrap_or((rest, ""));
        Self {
            action: action.to_owned(),
            extra: extra.to_owned(),
            at_start: phase == "start",
        }
    }

    pub fn stored(&self) -> String {
        let phase = if self.at_start { "start" } else { "end" };
        match (self.action.as_str(), self.extra.as_str()) {
            ("", _) => String::new(),
            (action, "") => format!("{action}::{phase}"),
            (action, extra) => format!("{action}::{extra}::{phase}"),
        }
    }

    pub fn new(action: &str) -> Self {
        Self {
            action: action.to_owned(),
            extra: if action.starts_with("ZOOM") { "50" } else { "" }.to_owned(),
            at_start: false,
        }
    }
}

/// A font as it is stored: a family, sometimes a style, and a size.
#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub family: String,
    pub size: f32,
}

impl Font {
    pub fn parse(stored: &str) -> Self {
        let stored = stored.trim();
        match stored.rsplit_once(' ') {
            Some((family, size)) if size.parse::<f32>().is_ok() => Self {
                family: family.trim_end_matches(',').to_owned(),
                size: size.parse().unwrap_or(10.),
            },
            _ => Self {
                family: stored.to_owned(),
                size: 10.,
            },
        }
    }

    pub fn stored(&self) -> String {
        format!("{} {}", self.family, self.size)
    }
}

/// The installed font families, by name.
pub fn fonts() -> Vec<String> {
    let printed = control::run(
        "fc-list",
        &["--format", "%{family[0]}\n"],
        Duration::from_secs(10),
    )
    .unwrap_or_default();
    let mut names: Vec<_> = printed
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty() && !name.starts_with('.'))
        .map(str::to_owned)
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    names
}

const PLAYERS: [&str; 3] = ["pw-play", "paplay", "aplay"];

pub fn play(file: &str) -> Result<(), String> {
    if !Path::new(file).is_file() {
        return Err("The sound file is gone.".into());
    }
    let mut problem = String::new();
    for player in PLAYERS {
        match control::run(player, &[file], Duration::from_secs(20)) {
            Ok(_) => return Ok(()),
            Err(error) => problem = error,
        }
    }
    Err(format!("The sound could not be played. {problem}"))
}

pub fn pick_sound() -> Result<Option<String>, String> {
    let kinds = ["*.oga", "*.ogg", "*.wav", "*.flac"];
    let picked = control::pick_file("Choose a sound", "Sounds", &kinds)?;
    Ok(picked.map(|path| path.to_string_lossy().into_owned()))
}

/// Shows the evening colors for ten seconds.
fn preview_night_light() -> Result<(), String> {
    const SERVICE: &str = "org.cinnamon.SettingsDaemon.Color";
    control::session_bus()
        .and_then(|bus| {
            bus.call_method(
                Some(SERVICE),
                "/org/cinnamon/SettingsDaemon/Color",
                Some(SERVICE),
                "NightLightPreview",
                &(10_u32,),
            )
        })
        .map(drop)
        .map_err(|error| control::refused(&error))
}

/// Apps read this file for their lists of recent files.
fn forget_recent_files() -> Result<(), String> {
    let folder = shellwiz::native::absolute("XDG_DATA_HOME")
        .or_else(|| Some(std::env::home_dir()?.join(".local/share")))
        .ok_or("There is no home folder.")?;
    let file = folder.join("recently-used.xbel");
    if !file.exists() {
        return Ok(());
    }
    let empty = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
        "<xbel version=\"1.0\"\n",
        "      xmlns:bookmark=\"http://www.freedesktop.org/standards/desktop-bookmarks\"\n",
        "      xmlns:mime=\"http://www.freedesktop.org/standards/shared-mime-info\"\n",
        "></xbel>\n",
    );
    control::save_file(&file, empty).map_err(|error| format!("The list stays. {error}"))
}

const NETWORK: &str = "org.freedesktop.NetworkManager";
const NETWORK_PATH: &str = "/org/freedesktop/NetworkManager";

/// Whether the system asks a server now and then if the internet works.
fn internet() -> Option<String> {
    let bus = control::system_bus().ok()?;
    let found = control::properties(&bus, NETWORK, NETWORK_PATH, NETWORK).ok()?;
    let read = |name: &str| found.get(name)?.downcast_ref::<bool>().ok();
    read("ConnectivityCheckAvailable")?.then_some(())?;
    Some(read("ConnectivityCheckEnabled")?.to_string())
}

fn check_internet(on: bool) -> Result<(), String> {
    control::asking_bus()
        .and_then(|bus| {
            bus.call_method(
                Some(NETWORK),
                NETWORK_PATH,
                Some("org.freedesktop.DBus.Properties"),
                "Set",
                &(
                    NETWORK,
                    "ConnectivityCheckEnabled",
                    zbus::zvariant::Value::from(on),
                ),
            )
        })
        .map(drop)
        .map_err(|error| control::refused(&error))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGES: &[&str] = &[
        "access",
        "clock",
        "display",
        "fonts",
        "gestures",
        "keyboard",
        "mouse",
        "multitasking",
        "notifications",
        "power",
        "privacy",
        "shell",
        "sound",
        "themes",
    ];

    /// Every row with the card it is on.
    fn rows() -> impl Iterator<Item = (&'static str, &'static Row)> {
        PAGES
            .iter()
            .flat_map(|id| tables::cards(id))
            .flat_map(|card| {
                let rows = card.rows.iter().chain(card.more);
                rows.map(move |row| (card.title, row))
            })
    }

    fn page(values: &[(&str, &str)]) -> Page {
        Page {
            values: values
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn every_row_can_be_shown_and_changed() {
        let mut seen = Vec::new();
        for (card, row) in rows() {
            assert!(!row.title.is_empty() && !row.title.ends_with('.'), "{card}");
            assert!(
                row.detail.is_empty() || row.detail.ends_with('.'),
                "{}",
                row.title
            );
            assert!(!seen.contains(&(card, row.id())), "{card} {}", row.title);
            seen.push((card, row.id()));
            match row.kind {
                Kind::Number(number) => {
                    assert!(number.min < number.max && number.step > 0., "{}", row.title);
                }
                Kind::Choice(choices) => assert!(choices.len() > 1, "{}", row.title),
                Kind::Together(choices) => {
                    let keys = |keys: &[(&'static str, &str)]| {
                        keys.iter().map(|key| key.0).collect::<Vec<_>>()
                    };
                    assert!(
                        choices
                            .iter()
                            .all(|(_, set)| keys(set) == keys(choices[0].1)),
                        "{} must write the same keys for every choice",
                        row.title
                    );
                }
                Kind::Button(action) => assert!(!action.label.is_empty()),
                _ => {}
            }
        }
        assert!(seen.len() > 150, "{}", seen.len());
    }

    /// Run on a computer with the desktop: every option must exist there, with
    /// the values the page offers.
    #[test]
    #[ignore = "needs an installed Cinnamon"]
    fn the_desktop_has_every_option() {
        let ask = |arguments: &[&str]| {
            control::run("gsettings", arguments, Duration::from_secs(5)).unwrap_or_default()
        };
        let mut wrong = Vec::new();
        for (card, row) in rows() {
            if matches!(row.schema, "" | TIMER | MODE | INTERNET) {
                continue;
            }
            let mut wanted: Vec<(&str, Option<&str>)> = Vec::new();
            match row.kind {
                Kind::Choice(choices) => {
                    wanted.extend(choices.iter().map(|(value, _)| (row.key, Some(*value))));
                }
                Kind::Together(choices) => wanted.extend(
                    choices
                        .iter()
                        .flat_map(|(_, keys)| *keys)
                        .map(|(key, value)| (*key, Some(*value))),
                ),
                Kind::Sound(Some(switch)) => wanted.extend([(switch, None), (row.key, None)]),
                _ => wanted.push((row.key, None)),
            }
            for (key, value) in wanted {
                let range = ask(&["range", row.schema, key]);
                let listed = !range.starts_with("enum")
                    || value.is_none_or(|value| range.contains(&format!("'{value}'")));
                if range.is_empty() || !listed {
                    wrong.push(format!("{card}: {} {key} {value:?}", row.schema));
                }
            }
            if let Some(need) = row.needs
                && ask(&["range", need.schema, need.key]).is_empty()
            {
                wrong.push(format!("{card}: needs {} {}", need.schema, need.key));
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn a_change_keeps_the_kind_of_the_old_value() {
        let row = |schema, key| Row {
            title: "A",
            detail: "",
            schema,
            key,
            kind: Kind::Switch,
            needs: None,
        };
        let mut page = page(&[
            ("timer sleep-ac", "300"),
            ("timer word", "'left'"),
            ("timer warmth", "uint32 2700"),
        ]);
        let store = |change: Option<Change>| change.map(|change| change.value);
        let (word, warmth) = (row(TIMER, "word"), row(TIMER, "warmth"));
        assert_eq!(page.number(&warmth), Some(2700.));
        assert_eq!(
            store(page.change(&word, "word", "it's")).as_deref(),
            Some("'it\\'s'")
        );
        assert_eq!(page.text(&word), "it's");
        assert_eq!(
            store(page.change(&warmth, "warmth", "3000")).as_deref(),
            Some("3000")
        );
        assert_eq!(page.change(&word, "gone", "1"), None);
    }

    #[test]
    fn gnome_uses_its_own_names() {
        let gnome = |schema| here(schema, Desktop::Gnome).unwrap();
        assert_eq!(
            gnome("org.cinnamon.desktop.interface"),
            "org.gnome.desktop.interface"
        );
        assert_eq!(gnome("org.cinnamon.muffin.x11"), "org.gnome.mutter.x11");
        assert_eq!(here("org.cinnamon.muffin", Desktop::Kde), None);
        assert_eq!(here("org.cinnamon", Desktop::Gnome), None);
    }

    #[test]
    fn corners_keep_commands_with_colons() {
        let corner = Corner::parse("xdg-open https://example.com:true:250");
        assert_eq!(corner.action, "xdg-open https://example.com");
        assert!(corner.on && corner.delay == 250);
        assert_eq!(corner.stored(), "xdg-open https://example.com:true:250");
        assert_eq!(Corner::parse(""), Corner::default());
    }

    #[test]
    fn gestures_round_trip() {
        for stored in [
            "WORKSPACE_NEXT::end",
            "ZOOM_IN::50::start",
            "EXEC::a b::end",
            "",
        ] {
            assert_eq!(Gesture::parse(stored).stored(), stored);
        }
        assert_eq!(Gesture::new("ZOOM_OUT").stored(), "ZOOM_OUT::50::end");
    }

    #[test]
    fn fonts_split_into_family_and_size() {
        let font = Font::parse("Ubuntu Medium 10");
        assert_eq!((font.family.as_str(), font.size), ("Ubuntu Medium", 10.));
        assert_eq!(font.stored(), "Ubuntu Medium 10");
        assert_eq!(Font::parse("Noto Sans 10.5").stored(), "Noto Sans 10.5");
        assert_eq!(Font::parse("Sans").stored(), "Sans 10");
    }

    #[test]
    fn touch_devices_are_told_apart() {
        let pad = "N: Name=\"A\"\nB: PROP=5\nB: EV=b\nB: ABS=2608000\n\nN: Name=\"B\"\nB: PROP=0\n";
        let stick = "N: Name=\"C\"\nB: PROP=21\nB: EV=7\n";
        let screen = "N: Name=\"D\"\nB: PROP=2\nB: ABS=2618000\n";
        let is_pad = |properties, absolute| properties & 1 != 0 && absolute;
        assert!(any_device(pad, is_pad));
        assert!(!any_device(stick, is_pad));
        assert!(!any_device(screen, is_pad));
    }
}
