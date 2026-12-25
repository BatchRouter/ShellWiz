//! Reads every option with what it came with, stores changes, and reads and
//! writes the files of settings.
use crate::{
    control::{self, Desktop},
    pages::options::native::{self as options, Card, Page, Row},
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

/// The pages that have rows in the tables of options.
pub const PAGES: [&str; 14] = [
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
/// The page called `clock` in the tables.
pub fn page_of(table: &'static str) -> &'static str {
    match table {
        "clock" => "date",
        "access" => "accessibility",
        other => other,
    }
}

/// A larger file is not one of ours.
pub const LARGEST: u64 = 1 << 20;
const UNDO: &str = "settings-before-load.json";

/// One page of options: what is set, and what the desktop came with.
pub struct Table {
    pub page: &'static str,
    pub now: Page,
    pub first: Page,
}

/// One value to write.
#[derive(Debug, PartialEq, Eq)]
pub enum Write {
    /// Back to what the desktop came with.
    Reset(String, &'static str),
    Set(options::Change),
}

/// The rows this computer has, each once. Takes a while.
pub fn read() -> Vec<Table> {
    let pages: Vec<_> = PAGES
        .iter()
        .map(|&table| (page_of(table), options::read(table)))
        .collect();
    let schemas: HashSet<String> = pages
        .iter()
        .flat_map(|(_, page)| rows(page))
        .map(|(_, row)| row.schema())
        .filter(|schema| schema.contains('.'))
        .collect();
    let mut first: HashMap<String, String> =
        schemas.iter().flat_map(|schema| defaults(schema)).collect();
    first.extend(timer_defaults(control::desktop()));
    pages
        .into_iter()
        .map(|(page, now)| Table {
            page,
            first: now.with_values(first.clone()),
            now,
        })
        .collect()
}

/// Every shown row with its card.
pub fn rows(page: &Page) -> impl Iterator<Item = (&'static Card, &Row)> {
    page.cards.iter().flat_map(|shown| {
        let rows = shown.rows.iter().chain(&shown.more);
        rows.map(move |row| (shown.card, row))
    })
}

/// The settings kept in memory hold nothing, so they answer with the values the
/// desktop came with.
fn defaults(schema: &str) -> Vec<(String, String)> {
    let arguments = [
        "GSETTINGS_BACKEND=memory",
        "gsettings",
        "list-recursively",
        schema,
    ];
    control::run("env", &arguments, Duration::from_secs(5))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (schema, rest) = line.split_once(' ')?;
            let (key, value) = rest.split_once(' ')?;
            Some((format!("{schema} {key}"), value.to_owned()))
        })
        .collect()
}

/// The screen and sleep timers are not kept under the names of their rows.
fn timer_defaults(desktop: Desktop) -> Vec<(String, String)> {
    let (power, screen) = match desktop {
        Desktop::Cinnamon => ("org.cinnamon.settings-daemon.plugins.power", None),
        Desktop::Gnome => (
            "org.gnome.settings-daemon.plugins.power",
            Some("org.gnome.desktop.session"),
        ),
        _ => return Vec::new(),
    };
    let mut stored: HashMap<_, _> = defaults(power).into_iter().collect();
    stored.extend(screen.into_iter().flat_map(defaults));
    timers(&stored, power, screen)
}

/// `screen` is where GNOME keeps the one time after which the screen is off.
fn timers(
    stored: &HashMap<String, String>,
    power: &str,
    screen: Option<&str>,
) -> Vec<(String, String)> {
    let number = |schema: &str, key: &str| {
        let printed = stored.get(&format!("{schema} {key}"))?;
        let value: i64 = printed.rsplit(' ').next()?.parse().ok()?;
        Some(value.max(0))
    };
    let sleep = |source: &str| {
        let action = stored.get(&format!("{power} sleep-inactive-{source}-type"))?;
        if action == "'nothing'" {
            return Some(0);
        }
        number(power, &format!("sleep-inactive-{source}-timeout"))
    };
    let (dark_ac, dark_battery) = match screen {
        Some(schema) => (number(schema, "idle-delay"), None),
        None => (
            number(power, "sleep-display-ac"),
            number(power, "sleep-display-battery"),
        ),
    };
    [
        ("screen-ac", dark_ac),
        ("sleep-ac", sleep("ac")),
        ("screen-battery", dark_battery),
        ("sleep-battery", sleep("battery")),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((format!("timer {key}"), value?.to_string())))
    .collect()
}

pub fn store(writes: Vec<Write>) -> Result<(), String> {
    let mut failed = None;
    for write in writes {
        let result = match write {
            Write::Reset(schema, key) => control::reset(&schema, key),
            Write::Set(change) => options::store(vec![change]),
        };
        // One refused key must not keep the others from being written.
        failed = failed.or(result.err());
    }
    failed.map_or(Ok(()), Err)
}

/// Asks for a file name. `None` when the person changed their mind.
fn ask_file(save: bool) -> Result<Option<PathBuf>, String> {
    let mut window = Command::new("zenity");
    window.args(["--file-selection", "--file-filter=Settings | *.json"]);
    if save {
        window.args([
            "--save",
            "--confirm-overwrite",
            "--title=Save the settings",
            "--filename=settings.json",
        ]);
    } else {
        window.arg("--title=Load settings");
    }
    let picked = window
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "No window for choosing files is installed.".to_owned())?;
    let path = String::from_utf8_lossy(&picked.stdout);
    let path = path.trim_end_matches('\n');
    Ok((picked.status.success() && !path.is_empty()).then(|| path.into()))
}

/// True when the file was written.
pub fn save_as(text: &str) -> Result<bool, String> {
    let Some(path) = ask_file(true)? else {
        return Ok(false);
    };
    control::save_file(&path, text).map_err(|_| "The file could not be written.".to_owned())?;
    Ok(true)
}

/// The text of a file the person chooses.
pub fn open() -> Result<Option<String>, String> {
    ask_file(false)?.map(|path| read_file(&path)).transpose()
}

fn read_file(path: &Path) -> Result<String, String> {
    let unreadable = |_| "The file could not be read.".to_owned();
    // A pipe or a device would never end.
    if !fs::metadata(path).map_err(unreadable)?.is_file() {
        return Err("This is not a file of settings.".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(LARGEST + 1).read_to_end(&mut bytes))
        .map_err(unreadable)?;
    if bytes.len() as u64 > LARGEST {
        return Err("The file is too large to be a file of settings.".into());
    }
    String::from_utf8(bytes).map_err(|_| "This is not a file of settings.".to_owned())
}

fn undo_file() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join(UNDO))
}

/// What a load changed is kept here before anything is written.
pub fn keep(text: &str) -> Result<(), String> {
    let failed = "The present settings could not be kept, so nothing changed.";
    let path = undo_file().ok_or(failed)?;
    path.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| control::save_file(&path, text))
        .map_err(|_| failed.to_owned())
}

pub fn kept() -> Option<String> {
    read_file(&undo_file()?).ok()
}

pub fn forget_kept() {
    if let Some(path) = undo_file() {
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timers_that_do_nothing_are_never() {
        let stored = [
            ("p sleep-inactive-ac-type", "'nothing'"),
            ("p sleep-inactive-ac-timeout", "1200"),
            ("p sleep-inactive-battery-type", "'suspend'"),
            ("p sleep-inactive-battery-timeout", "uint32 900"),
            ("p sleep-display-ac", "600"),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .into();
        let found = timers(&stored, "p", None);
        let wanted = [
            ("timer screen-ac", "600"),
            ("timer sleep-ac", "0"),
            ("timer sleep-battery", "900"),
        ]
        .map(|(name, value)| (name.to_owned(), value.to_owned()));
        assert_eq!(found, wanted);
    }

    #[test]
    fn a_file_over_one_megabyte_is_refused() {
        let path = std::env::temp_dir().join(format!("shellwiz-large-{}", std::process::id()));
        fs::write(&path, vec![b' '; LARGEST as usize + 1]).unwrap();
        let large = read_file(&path);
        fs::write(&path, "{}").unwrap();
        let small = read_file(&path);
        fs::remove_file(path).unwrap();
        assert!(large.unwrap_err().contains("too large"));
        assert_eq!(small.unwrap(), "{}");
    }
}
