//! The themes of other apps: windows, icons and the pointer.
use crate::{
    app_theme,
    control::{self, Desktop},
    qt_theme,
};
use std::{collections::BTreeSet, fs, path::PathBuf};

const PORTAL: &str = "org.x.apps.portal";
const SCHEME: &str = "color-scheme";

#[derive(Clone, Default)]
pub struct Status {
    pub matching: bool,
    pub apps: Choice,
    pub icons: Choice,
    pub pointer: Choice,
    /// `None` on desktops without this choice.
    pub scheme: Option<String>,
}

#[derive(Clone, Default)]
pub struct Choice {
    pub current: String,
    pub names: Vec<String>,
}

pub enum Change {
    Matching(bool),
    Apps(String),
    Icons(String),
    Pointer(String),
    Scheme(&'static str),
}

fn schema() -> Option<&'static str> {
    match control::desktop() {
        Desktop::Cinnamon => Some("org.cinnamon.desktop.interface"),
        Desktop::Gnome => Some("org.gnome.desktop.interface"),
        _ => None,
    }
}

/// The desktop's own schema, or the one apps read through the portal.
fn scheme() -> Option<&'static str> {
    [PORTAL, "org.gnome.desktop.interface"]
        .into_iter()
        .find(|schema| control::has_key(schema, SCHEME))
}

pub fn read() -> Option<Status> {
    let schema = schema()?;
    let matching = app_theme::matching()?;
    let choice = |key, names| Choice {
        current: control::get(schema, key).unwrap_or_default(),
        names,
    };
    Some(Status {
        matching,
        apps: choice(
            "gtk-theme",
            names("themes", |theme| {
                theme.join("gtk-3.0/gtk.css").is_file()
                    && !theme
                        .file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with(app_theme::SHARED))
            }),
        ),
        icons: choice(
            "icon-theme",
            names("icons", |theme| {
                fs::read_to_string(theme.join("index.theme")).is_ok_and(|index| {
                    index.lines().any(|line| line.starts_with("Directories="))
                        && !index.lines().any(|line| line.trim() == "Hidden=true")
                })
            }),
        ),
        pointer: choice(
            "cursor-theme",
            names("icons", |theme| theme.join("cursors").is_dir()),
        ),
        scheme: scheme().and_then(|schema| control::get(schema, SCHEME).ok()),
    })
}

/// Installed themes, by name.
fn names(kind: &str, usable: impl Fn(&PathBuf) -> bool) -> Vec<String> {
    let home = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(format!(".{kind}")));
    let found: BTreeSet<_> = shellwiz::catalog::data_dirs()
        .into_iter()
        .map(|folder| folder.join(kind))
        .chain(home)
        .flat_map(|folder| fs::read_dir(folder).into_iter().flatten().flatten())
        .map(|entry| entry.path())
        .filter(usable)
        .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
        .collect();
    let mut names: Vec<_> = found.into_iter().collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

pub fn apply(change: Change) -> Result<(), String> {
    let schema = schema().ok_or("This desktop keeps its themes somewhere else.")?;
    match change {
        Change::Matching(on) => {
            app_theme::set_matching(on).and_then(|()| qt_theme::set_matching(on))
        }
        Change::Apps(name) => control::set(schema, "gtk-theme", &control::text(&name)),
        Change::Icons(name) => {
            control::set(schema, "icon-theme", &control::text(&name))?;
            shellwiz::catalog::icon_theme::forget();
            Ok(())
        }
        Change::Pointer(name) => control::set(schema, "cursor-theme", &control::text(&name)),
        Change::Scheme(value) => control::set(
            scheme().ok_or("This desktop has no such choice.")?,
            SCHEME,
            &control::text(value),
        ),
    }
}
