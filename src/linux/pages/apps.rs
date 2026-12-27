//! Default apps, startup apps, what happens with a connected device, and
//! removing installed apps.
use crate::{
    catalog::{
        self, Entry, Kind,
        desktop_entry::{self, DesktopEntry, Environment, Index, find_program, keys, unescape},
        icon_theme,
    },
    control,
    packages::{self, Change, ChangeKind, Event, Failure, INSTALLED, ONLY_TRUSTED, SIMULATE},
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::Duration,
};

#[path = "apps/installed.rs"]
mod installed;
#[path = "apps/startup.rs"]
mod startup;
pub use installed::{
    Installed, Plan, Source, can_remove, installed, needs_plan, note, others, plan, removable,
    remove,
};
pub use startup::{
    Startup, add_command, add_startup, remove_startup, set_delay, set_startup, startable, startup,
};

/// Whether other apps can show our open and save window, and whether they do.
pub fn file_window() -> (bool, bool) {
    crate::portal_setup::places().map_or((false, false), |places| {
        let on = crate::portal_setup::is_on(&places);
        (on || crate::portal_setup::can(&places), on)
    })
}

pub fn use_file_window(on: bool) -> Result<(), String> {
    const FAILED: &str = "The choice could not be saved.";
    let places = crate::portal_setup::places().ok_or(FAILED)?;
    let program = std::env::current_exe().map_err(|_| FAILED)?;
    let done = if on {
        crate::portal_setup::on(&places, &program)
    } else {
        crate::portal_setup::off(&places)
    };
    done.map_err(|error| {
        crate::log(&format!("The open and save window for other apps: {error}"));
        FAILED
    })?;
    crate::file_chooser::reload();
    Ok(())
}

const QUICK: Duration = Duration::from_secs(10);
/// The desktop lets the page choose the app for a kind of file.
pub const CHOOSES: bool = true;
/// Seconds that a startup app can wait.
pub const DELAYS: &[u32] = &[0, 5, 10, 20, 30, 60];
pub const REMOVING: &str = "Removing the app. It may ask for your password.";

/// Only a system without `CHOOSES` has a page of its own for this.
pub fn open_choices() -> Result<(), String> {
    Ok(())
}

/// The files each job covers. The first type decides which app is shown, and
/// a name that ends in `/` or `-` stands for every type that starts with it.
const ROLES: [(&str, &[&str]); 14] = [
    (
        "Web browser",
        &[
            "x-scheme-handler/https",
            "x-scheme-handler/http",
            "text/html",
            "application/xhtml+xml",
        ],
    ),
    ("Mail", &["x-scheme-handler/mailto", "message/rfc822"]),
    ("Calendar", &["text/calendar", "x-scheme-handler/webcal"]),
    (
        "Files and folders",
        &["inode/directory", "x-scheme-handler/trash"],
    ),
    ("Photos", &["image/jpeg", "image/"]),
    ("Music", &["audio/mpeg", "audio/"]),
    ("Video", &["video/mp4", "video/"]),
    ("PDF", &["application/pdf"]),
    (
        "Documents",
        &[
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "application/vnd.oasis.opendocument.text",
            "application/msword",
            "application/rtf",
            "text/rtf",
        ],
    ),
    (
        "Spreadsheets",
        &[
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "application/vnd.oasis.opendocument.spreadsheet",
            "application/vnd.ms-excel",
            "text/csv",
        ],
    ),
    (
        "Presentations",
        &[
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "application/vnd.oasis.opendocument.presentation",
            "application/vnd.ms-powerpoint",
        ],
    ),
    ("Text files", &["text/plain"]),
    (
        "Source code",
        &[
            "text/x-python",
            "text/x-",
            "application/x-shellscript",
            "application/json",
        ],
    ),
    (
        "Archives",
        &[
            "application/zip",
            "application/x-7z-compressed",
            "application/x-compressed-tar",
            "application/x-tar",
            "application/x-xz-compressed-tar",
            "application/vnd.rar",
        ],
    ),
];

const CALCULATOR: &str = "org.cinnamon.desktop.default-applications.calculator";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    /// An index into `ROLES`.
    Files(usize),
    Terminal,
    Calculator,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    /// The name of its launcher file.
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Role {
    pub job: Job,
    pub name: &'static str,
    pub current: Option<App>,
    pub apps: Vec<App>,
}

fn read_text(path: &Path) -> Option<String> {
    let small = std::fs::metadata(path).ok()?.len() < 512 * 1024;
    small.then(|| std::fs::read_to_string(path).ok()).flatten()
}

/// The job, its name, where the choice is kept and the category of its apps.
const PROGRAMS: [(Job, &str, &str, &str); 2] = [
    (
        Job::Terminal,
        "Terminal",
        catalog::TERMINAL,
        "TerminalEmulator",
    ),
    (Job::Calculator, "Calculator", CALCULATOR, "Calculator"),
];

pub fn roles() -> Vec<Role> {
    let index = desktop_entry::index();
    let files = (0..ROLES.len()).map(|at| file_role(&index, at));
    let mut roles: Vec<_> = files.collect();
    for program in &PROGRAMS {
        if control::has_key(program.2, "exec") {
            roles.push(program_role(&index, program));
        }
    }
    roles.retain(|role| !role.apps.is_empty());
    roles
}

fn file_role(index: &Index, at: usize) -> Role {
    let (name, types) = ROLES[at];
    let (usual, ids) = catalog::apps_for_type(types[0]);
    let current = usual.then(|| index.by_id(&ids[0])).flatten().map(app);
    let apps = distinct(
        ids.iter()
            .filter_map(|id| index.by_id(id))
            .filter(|entry| entry.shown)
            .map(app),
    );
    Role {
        job: Job::Files(at),
        name,
        current,
        apps,
    }
}

fn program_role(
    index: &Index,
    &(job, name, schema, category): &(Job, &'static str, &str, &str),
) -> Role {
    let entries: Vec<_> = index
        .entries
        .iter()
        .filter(|entry| entry.shown && has_category(&entry.path, category))
        .collect();
    let program = control::get(schema, "exec").unwrap_or_default();
    let current = entries
        .iter()
        .find(|entry| !program.is_empty() && runs(entry, &program))
        .map(|entry| app(entry));
    Role {
        job,
        name,
        current,
        apps: distinct(entries.into_iter().map(app)),
    }
}

/// Starts the app that was chosen for a job, or the first one that can do it.
pub fn start_usual(name: &str) -> Result<(), String> {
    let index = desktop_entry::index();
    let files = ROLES.iter().position(|(job, _)| *job == name);
    let role = match files {
        Some(at) => file_role(&index, at),
        None => {
            let mut programs = PROGRAMS.iter();
            let program = programs.find(|program| program.1 == name);
            program_role(&index, program.ok_or("There is no such app.")?)
        }
    };
    let app = role.current.or_else(|| role.apps.into_iter().next());
    let entry = app.as_ref().and_then(|app| index.by_id(&app.id));
    let entry = entry.ok_or_else(|| format!("No app is installed for: {name}."))?;
    catalog::launch(&Entry {
        label: entry.name.clone(),
        path: entry.path.clone(),
        kind: Kind::App,
    })
}

fn app(entry: &DesktopEntry) -> App {
    App {
        id: entry.id.clone(),
        name: entry.name.clone(),
    }
}

/// Two launchers of one app look the same in a list, so only the first stays.
fn distinct(apps: impl Iterator<Item = App>) -> Vec<App> {
    let mut seen = HashSet::new();
    apps.filter(|app| seen.insert(app.name.clone())).collect()
}

fn has_category(path: &Path, wanted: &str) -> bool {
    read_text(path).is_some_and(|text| {
        keys(&text)
            .get("Categories")
            .is_some_and(|list| list.split(';').any(|category| category == wanted))
    })
}

fn runs(entry: &DesktopEntry, program: &str) -> bool {
    program.rsplit('/').next() == Some(entry.program.as_str())
}

/// The types of one job that an app says it can open.
fn covered(types: &[&str], declared: &str) -> Vec<String> {
    let mut found = vec![types[0].to_owned()];
    for one in declared.split(';').map(str::trim) {
        let wanted = types.iter().any(|pattern| {
            *pattern == one || (pattern.ends_with(['/', '-']) && one.starts_with(pattern))
        });
        if wanted && !found.iter().any(|known| known == one) {
            found.push(one.to_owned());
        }
    }
    found
}

pub fn choose(job: Job, id: &str) -> Result<(), String> {
    let index = desktop_entry::index();
    let entry = index.by_id(id).ok_or("This app is no longer installed.")?;
    let at = match job {
        Job::Files(at) => at,
        Job::Terminal => {
            control::set(catalog::TERMINAL, "exec", &command(entry)?)?;
            return control::set(catalog::TERMINAL, "exec-arg", run_option(&entry.program));
        }
        Job::Calculator => return control::set(CALCULATOR, "exec", &command(entry)?),
    };
    let text = read_text(&entry.path).unwrap_or_default();
    let declared = keys(&text).get("MimeType").copied().unwrap_or_default();
    let types = covered(ROLES[at].1, declared);
    for one in &types {
        set_type(one, id)?;
    }
    // Another file with settings can win over the one that was written.
    let (usual, ids) = catalog::apps_for_type(&types[0]);
    if usual && ids[0] == id {
        Ok(())
    } else {
        Err("Another setting of this desktop decides which app is used, so nothing changed.".into())
    }
}

fn set_type(kind: &str, id: &str) -> Result<(), String> {
    control::run("gio", &["mime", kind, id], QUICK)
        .map(drop)
        .map_err(|_| "The app could not be made the usual one.".into())
}

/// What to store so that the desktop finds the program again.
fn command(entry: &DesktopEntry) -> Result<String, String> {
    let flatpaks: Vec<_> = catalog::data_dirs()
        .into_iter()
        .filter(|folder| folder.ends_with("flatpak/exports/share"))
        .filter_map(|folder| Some(folder.parent()?.join("bin")))
        .collect();
    command_in(entry, &Environment::current().path, &flatpaks)
        .ok_or_else(|| format!("{} cannot be started from here.", entry.name))
}

/// The program's name when `path` leads to it, and otherwise where it is.
fn command_in(entry: &DesktopEntry, path: &[PathBuf], flatpaks: &[PathBuf]) -> Option<String> {
    let line = desktop_entry::command_line(entry).ok()?;
    let started = desktop_entry::started(&mut line.iter())?;
    let named = find_program(&entry.program, path);
    let wanted = if started.rsplit('/').next() == Some("flatpak") && entry.program != "flatpak" {
        // Flatpak exports a starter with the app's ID as its name.
        match named {
            Some(_) => return Some(entry.program.clone()),
            None => find_program(&entry.program, flatpaks)?,
        }
    } else {
        let wanted = find_program(started, path)?;
        let real = |file: &Path| std::fs::canonicalize(file).ok();
        if named.is_some_and(|named| real(&named) == real(&wanted)) {
            return Some(entry.program.clone());
        }
        wanted
    };
    wanted.to_str().map(str::to_owned)
}

/// What a terminal wants before a command it should run.
fn run_option(program: &str) -> &'static str {
    match program {
        "gnome-terminal" | "kgx" | "ptyxis" => "--",
        "xfce4-terminal" | "mate-terminal" => "-x",
        _ => "-e",
    }
}

const ENABLED: &str = "X-GNOME-Autostart-enabled";
const DELAY: &str = "X-GNOME-Autostart-Delay";

const MEDIA: [&str; 2] = [
    "org.cinnamon.desktop.media-handling",
    "org.gnome.desktop.media-handling",
];
const START: &str = "autorun-x-content-start-app";
const IGNORE: &str = "autorun-x-content-ignore";
const FOLDER: &str = "autorun-x-content-open-folder";

/// The switches, by their GSettings key.
pub const MOUNT: &str = "automount";
pub const OPEN: &str = "automount-open";
pub const NEVER: &str = "autorun-never";

const CONTENTS: [(&str, &str); 14] = [
    ("Photos on a camera or card", "x-content/image-dcf"),
    ("Music player", "x-content/audio-player"),
    ("E-book reader", "x-content/ebook-reader"),
    ("Programs", "x-content/unix-software"),
    ("Windows programs", "x-content/win32-software"),
    ("Music CD", "x-content/audio-cdda"),
    ("Music DVD", "x-content/audio-dvd"),
    ("Video DVD", "x-content/video-dvd"),
    ("Blu-ray video", "x-content/video-bluray"),
    ("Video CD", "x-content/video-vcd"),
    ("Picture CD", "x-content/image-picturecd"),
    ("Blank CD", "x-content/blank-cd"),
    ("Blank DVD", "x-content/blank-dvd"),
    ("Blank Blu-ray", "x-content/blank-bd"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Ask,
    Nothing,
    Folder,
    App(App),
}

#[derive(Clone, Debug)]
pub struct Content {
    pub kind: &'static str,
    pub name: &'static str,
    pub action: Action,
    pub apps: Vec<App>,
}

#[derive(Clone, Debug)]
pub struct Media {
    pub mount: bool,
    pub open: bool,
    pub never: bool,
    pub contents: Vec<Content>,
}

fn media_schema() -> Option<&'static str> {
    let wanted = match control::desktop() {
        control::Desktop::Cinnamon => MEDIA[0],
        control::Desktop::Gnome => MEDIA[1],
        _ => return None,
    };
    control::has_key(wanted, MOUNT).then_some(wanted)
}

/// `None` where the desktop has no such settings.
pub fn media() -> Option<Media> {
    let schema = media_schema()?;
    let flag = |key: &str| control::get(schema, key).is_ok_and(|value| value == "true");
    let list = |key: &str| control::strings(&control::get(schema, key).unwrap_or_default());
    let (start, ignore, folder) = (list(START), list(IGNORE), list(FOLDER));
    let index = desktop_entry::index();
    let contents = CONTENTS
        .iter()
        .map(|&(name, kind)| {
            let (usual, ids) = catalog::apps_for_type(kind);
            let apps: Vec<App> = distinct(ids.iter().filter_map(|id| index.by_id(id)).map(app));
            let has = |list: &[String]| list.iter().any(|one| one == kind);
            let action = if has(&start) && usual && !apps.is_empty() {
                Action::App(apps[0].clone())
            } else if has(&ignore) {
                Action::Nothing
            } else if has(&folder) {
                Action::Folder
            } else {
                Action::Ask
            };
            Content {
                kind,
                name,
                action,
                apps,
            }
        })
        .collect();
    Some(Media {
        mount: flag(MOUNT),
        open: flag(OPEN),
        never: flag(NEVER),
        contents,
    })
}

pub fn set_media(key: &str, on: bool) -> Result<(), String> {
    let schema = media_schema().ok_or("This desktop has no such setting.")?;
    control::set(schema, key, if on { "true" } else { "false" })
}

pub fn set_content(kind: &str, action: &Action) -> Result<(), String> {
    let schema = media_schema().ok_or("This desktop has no such setting.")?;
    if let Action::App(app) = action {
        set_type(kind, &app.id)?;
    }
    let wanted = match action {
        Action::Ask => "",
        Action::Nothing => IGNORE,
        Action::Folder => FOLDER,
        Action::App(_) => START,
    };
    for key in [START, IGNORE, FOLDER] {
        let old = control::strings(&control::get(schema, key)?);
        let mut new: Vec<_> = old.iter().filter(|one| *one != kind).cloned().collect();
        if key == wanted {
            new.push(kind.to_owned());
        }
        if new != old {
            let quoted: Vec<_> = new.iter().map(|one| control::text(one)).collect();
            // An empty list needs its type spelled out.
            let value = match quoted.is_empty() {
                true => "@as []".to_owned(),
                false => format!("[{}]", quoted.join(", ")),
            };
            control::set(schema, key, &value)?;
        }
    }
    Ok(())
}

/// Parts nobody gets back easily once they are gone.
const NEEDED: [&str; 26] = [
    "apt",
    "bash",
    "cinnamon",
    "cinnamon-session",
    "cinnamon-settings-daemon",
    "dbus",
    "dpkg",
    "gdm3",
    "gnome-session",
    "gnome-shell",
    "libc6",
    "lightdm",
    "muffin",
    "nemo",
    "network-manager",
    "packagekit",
    "pipewire",
    "pkexec",
    "plasma-desktop",
    "plasma-workspace",
    "polkitd",
    "sddm",
    "sudo",
    "systemd",
    "xserver-xorg",
    "xserver-xorg-core",
];

#[cfg(test)]
#[path = "apps/tests.rs"]
mod tests;
#[cfg(test)]
use installed::*;
#[cfg(test)]
use startup::*;
