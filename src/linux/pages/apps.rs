//! Default apps, startup apps, what happens with a connected device, and
//! removing installed apps.
use crate::{
    catalog::{
        self,
        desktop_entry::{self, DesktopEntry, Environment, find_program, keys, unescape},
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

const QUICK: Duration = Duration::from_secs(10);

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
    ("Files and folders", &["inode/directory"]),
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

pub fn roles() -> Vec<Role> {
    let index = desktop_entry::index();
    let mut roles = Vec::new();
    for (at, (name, types)) in ROLES.iter().enumerate() {
        let (usual, ids) = catalog::apps_for_type(types[0]);
        let current = usual.then(|| index.by_id(&ids[0])).flatten().map(app);
        let apps = distinct(
            ids.iter()
                .filter_map(|id| index.by_id(id))
                .filter(|entry| entry.shown)
                .map(app),
        );
        roles.push(Role {
            job: Job::Files(at),
            name,
            current,
            apps,
        });
    }
    for (job, name, schema, category) in [
        (
            Job::Terminal,
            "Terminal",
            catalog::TERMINAL,
            "TerminalEmulator",
        ),
        (Job::Calculator, "Calculator", CALCULATOR, "Calculator"),
    ] {
        if !control::has_key(schema, "exec") {
            continue;
        }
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
        roles.push(Role {
            job,
            name,
            current,
            apps: distinct(entries.into_iter().map(app)),
        });
    }
    roles.retain(|role| !role.apps.is_empty());
    roles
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
            control::set(catalog::TERMINAL, "exec", &entry.program)?;
            return control::set(catalog::TERMINAL, "exec-arg", run_option(&entry.program));
        }
        Job::Calculator => return control::set(CALCULATOR, "exec", &entry.program),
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

/// What a terminal wants before a command it should run.
fn run_option(program: &str) -> &'static str {
    match program {
        "gnome-terminal" | "kgx" | "ptyxis" => "--",
        "xfce4-terminal" | "mate-terminal" => "-x",
        _ => "-e",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Startup {
    /// The file name, which is the same in every folder that has one.
    pub file: String,
    pub name: String,
    pub detail: String,
    pub on: bool,
    /// Added by the person, so it can be taken away again.
    pub own: bool,
    /// Seconds to wait after signing in.
    pub delay: u32,
}

const ENABLED: &str = "X-GNOME-Autostart-enabled";
const DELAY: &str = "X-GNOME-Autostart-Delay";

fn own_startup() -> Option<PathBuf> {
    shellwiz::native::settings_base().map(|folder| folder.join("autostart"))
}

fn system_startup() -> Vec<PathBuf> {
    let folders = std::env::var_os("XDG_CONFIG_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/etc/xdg".into());
    std::env::split_paths(&folders)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join("autostart"))
        .collect()
}

pub fn startup() -> Vec<Startup> {
    let env = Environment::current();
    let mut found: Vec<Startup> = Vec::new();
    let mut seen = HashSet::new();
    let own = own_startup();
    let system = system_startup();
    for folder in own.iter().chain(&system) {
        for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(name) = file.file_name().into_string() else {
                continue;
            };
            if !name.ends_with(".desktop") || !seen.insert(name.clone()) {
                continue;
            }
            let Some(text) = read_text(&file.path()) else {
                continue;
            };
            let only_own =
                Some(folder) == own.as_ref() && !system.iter().any(|f| f.join(&name).exists());
            found.extend(startup_from(&text, &name, only_own, &env));
        }
    }
    found.sort_by_key(|entry| entry.name.to_lowercase());
    found
}

/// `None` for parts of the system and for what belongs to another desktop.
fn startup_from(text: &str, file: &str, own: bool, env: &Environment) -> Option<Startup> {
    let keys = keys(text);
    let raw = |key: &str| keys.get(key).copied().unwrap_or_default();
    let localized = |key: &str| {
        env.locales
            .iter()
            .map(|locale| unescape(raw(&format!("{key}[{locale}]"))))
            .find(|value| !value.is_empty())
            .unwrap_or_else(|| unescape(raw(key)))
    };
    let listed = |key: &str| {
        raw(key)
            .split(';')
            .any(|name| env.desktops.iter().any(|desktop| desktop == name))
    };
    if raw("NoDisplay") == "true"
        || raw("Exec").is_empty()
        || listed("NotShowIn")
        || !(raw("OnlyShowIn").is_empty() || listed("OnlyShowIn"))
    {
        return None;
    }
    let name = localized("Name");
    let comment = localized("Comment");
    Some(Startup {
        file: file.to_owned(),
        name: if name.is_empty() {
            file.trim_end_matches(".desktop").to_owned()
        } else {
            name
        },
        detail: if comment.is_empty() {
            unescape(raw("Exec"))
        } else {
            comment
        },
        on: raw("Hidden") != "true" && raw(ENABLED) != "false",
        own,
        delay: raw(DELAY).parse().unwrap_or(0),
    })
}

/// The text with one value of the main group changed or added.
fn with_key(text: &str, key: &str, value: &str) -> String {
    let mut out = String::with_capacity(text.len() + key.len() + value.len() + 2);
    let mut inside = false;
    let mut done = false;
    let line = format!("{key}={value}\n");
    for old in text.lines() {
        let trimmed = old.trim();
        if trimmed.starts_with('[') {
            if inside && !done {
                out.push_str(&line);
                done = true;
            }
            inside = trimmed == "[Desktop Entry]";
        } else if inside
            && trimmed
                .split_once('=')
                .is_some_and(|(name, _)| name.trim_end() == key)
        {
            if !done {
                out.push_str(&line);
                done = true;
            }
            continue;
        }
        out.push_str(old);
        out.push('\n');
    }
    if inside && !done {
        out.push_str(&line);
    }
    out
}

/// A plain file name, so it never leaves the startup folder.
fn startup_name(file: &str) -> Result<&str, String> {
    let plain = file.ends_with(".desktop") && !file.contains('/') && !file.starts_with('.');
    plain
        .then_some(file)
        .ok_or("This name cannot be used.".into())
}

/// Written next to the old file first, so a full disk cannot leave half of it.
/// A link is replaced, never followed.
fn write_startup(file: &str, text: &str) -> Result<(), String> {
    let folder = own_startup().ok_or("There is no settings folder.")?;
    let path = folder.join(startup_name(file)?);
    let draft = path.with_extension("desktop.new");
    std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(&draft, text))
        .and_then(|()| std::fs::rename(&draft, &path))
        .map_err(|error| format!("The startup app could not be saved. {error}"))
}

fn startup_text(file: &str) -> Result<String, String> {
    let file = startup_name(file)?;
    own_startup()
        .into_iter()
        .chain(system_startup())
        .find_map(|folder| read_text(&folder.join(file)))
        .ok_or_else(|| "This startup app is no longer there.".into())
}

/// Changes a copy in the person's own folder, which the system reads first.
pub fn set_startup(file: &str, on: bool) -> Result<(), String> {
    let mut text = startup_text(file)?;
    if on && keys(&text).get("Hidden") == Some(&"true") {
        text = with_key(&text, "Hidden", "false");
    }
    write_startup(
        file,
        &with_key(&text, ENABLED, if on { "true" } else { "false" }),
    )
}

pub fn set_delay(file: &str, seconds: u32) -> Result<(), String> {
    write_startup(
        file,
        &with_key(&startup_text(file)?, DELAY, &seconds.to_string()),
    )
}

pub fn remove_startup(file: &str) -> Result<(), String> {
    let folder = own_startup().ok_or("There is no settings folder.")?;
    std::fs::remove_file(folder.join(startup_name(file)?))
        .map_err(|error| format!("The startup app could not be removed. {error}"))
}

/// Starts an installed app at every sign-in.
pub fn add_startup(id: &str) -> Result<(), String> {
    let index = desktop_entry::index();
    let entry = index.by_id(id).ok_or("This app is no longer installed.")?;
    let text = read_text(&entry.path).ok_or("The app's launcher could not be read.")?;
    write_startup(id, &with_key(&text, ENABLED, "true"))
}

/// Starts a typed command at every sign-in.
pub fn add_command(name: &str, command: &str) -> Result<(), String> {
    let text = command_text(name, command)?;
    let env = Environment::current();
    let entry = desktop_entry::parse(&text, "", Path::new("/"), &env)
        .ok_or("This command cannot be used. Check its quotes.")?;
    let line = desktop_entry::command_line(&entry)?;
    if find_program(&line[0], &env.path).is_none() {
        return Err(format!("There is no program called {}.", line[0]));
    }
    let stem: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(40)
        .collect();
    let stem = match stem.trim_matches('-') {
        "" => "command",
        stem => stem,
    };
    let folder = own_startup().ok_or("There is no settings folder.")?;
    let file = (1..100)
        .map(|number| match number {
            1 => format!("{stem}.desktop"),
            _ => format!("{stem}-{number}.desktop"),
        })
        .find(|file| {
            std::fs::symlink_metadata(folder.join(file)).is_err()
                && !system_startup().iter().any(|f| f.join(file).exists())
        })
        .ok_or("There are too many startup apps with this name.")?;
    write_startup(&file, &text)
}

fn command_text(name: &str, command: &str) -> Result<String, String> {
    let (name, command) = (name.trim(), command.trim());
    if name.is_empty() || command.is_empty() {
        return Err("Enter a name and a command.".into());
    }
    if name.chars().chain(command.chars()).any(char::is_control) {
        return Err("Use one line for each.".into());
    }
    let escape = |value: &str| value.replace('\\', "\\\\");
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={}\n{ENABLED}=true\n",
        escape(name),
        // A percent sign has a meaning of its own in a launcher.
        escape(command).replace('%', "%%"),
    ))
}

/// Every app that can be started, for adding one.
pub fn startable() -> Vec<App> {
    let index = desktop_entry::index();
    let mut apps = distinct(index.entries.iter().filter(|e| e.shown).map(app));
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// Installed for everyone from the system's packages.
    System,
    Flatpak {
        id: String,
        own: bool,
    },
    /// Only a launcher in the person's own folder.
    Launcher,
    /// From something this page cannot remove.
    Other,
}

#[derive(Clone)]
pub struct Installed {
    pub name: String,
    pub detail: String,
    pub path: PathBuf,
    pub source: Source,
    pub art: Option<icon_theme::Art>,
}

/// Every app in the menu, with its icon drawn `edge` pixels large.
pub fn installed(edge: u32) -> Vec<Installed> {
    let env = Environment::current();
    let own = shellwiz::native::absolute("XDG_DATA_HOME")
        .or_else(|| shellwiz::native::absolute("HOME").map(|home| home.join(".local/share")));
    let mut seen = HashSet::new();
    let mut apps: Vec<_> = desktop_entry::index()
        .entries
        .iter()
        // The pages of the desktop's own settings are launchers too.
        .filter(|entry| entry.shown && entry.program != "cinnamon-settings")
        .filter(|entry| seen.insert((entry.name.clone(), entry.exec.clone())))
        .map(|entry| Installed {
            name: entry.name.clone(),
            detail: comment(&entry.path, &env),
            source: source(&entry.path, &entry.program, own.as_deref()),
            path: entry.path.clone(),
            art: icon_theme::art(&entry.icon, edge),
        })
        .collect();
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

fn comment(path: &Path, env: &Environment) -> String {
    let text = read_text(path).unwrap_or_default();
    let keys = keys(&text);
    env.locales
        .iter()
        .find_map(|locale| keys.get(format!("Comment[{locale}]").as_str()))
        .or_else(|| keys.get("Comment"))
        .map(|value| unescape(value))
        .unwrap_or_default()
}

fn source(path: &Path, program: &str, own: Option<&Path>) -> Source {
    let exported = "flatpak/exports/share/applications";
    let flatpak = |own| Source::Flatpak {
        id: program.to_owned(),
        own,
    };
    if path.starts_with(Path::new("/var/lib").join(exported)) {
        flatpak(false)
    } else if own.is_some_and(|own| path.starts_with(own.join(exported))) {
        flatpak(true)
    } else if own.is_some_and(|own| path.starts_with(own)) {
        Source::Launcher
    } else if path.starts_with("/usr/share/applications") {
        Source::System
    } else {
        Source::Other
    }
}

/// What removing an app would do. The first change is the app itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    package: String,
    pub changes: Vec<Change>,
}

/// Asks the system what would go, without changing anything.
pub fn plan(path: &Path) -> Result<Plan, String> {
    let file = path
        .to_str()
        .ok_or("This app has a name that cannot be used.")?;
    let mut owners = Vec::new();
    packages::transaction("SearchFiles", &(INSTALLED, &[file][..]), |event| {
        if let Event::Package(_, id, _) = event {
            owners.push(id);
        }
    })
    .map_err(reason)?;
    let [package] = <[String; 1]>::try_from(owners).map_err(|found| match found.len() {
        0 => "No package of the system owns this app, so it cannot be removed from here.",
        _ => "More than one package owns this app, so it cannot be removed from here.",
    })?;
    let changes = simulate(&package)?;
    Ok(Plan { package, changes })
}

fn simulate(package: &str) -> Result<Vec<Change>, String> {
    let mut changes = Vec::new();
    packages::transaction(
        "RemovePackages",
        &(ONLY_TRUSTED | SIMULATE, &[package][..], true, false),
        |event| {
            if let Event::Package(info, id, _) = event {
                changes.extend(packages::change(info, &id));
            }
        },
    )
    .map_err(reason)?;
    let name = packages::parts(package).0;
    if !changes
        .iter()
        .any(|c| c.kind == ChangeKind::Remove && c.name == name)
    {
        changes.insert(0, itself(package));
    }
    // The app first, then what goes with it.
    changes.sort_by_key(|change| change.name != name);
    allowed(&changes)?;
    Ok(changes)
}

fn itself(package: &str) -> Change {
    let (name, version, arch) = packages::parts(package);
    Change {
        kind: ChangeKind::Remove,
        name,
        version,
        arch,
    }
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

fn allowed(changes: &[Change]) -> Result<(), String> {
    let gone = |change: &&Change| {
        change.kind == ChangeKind::Remove
            && (NEEDED.contains(&change.name.as_str()) || change.name.starts_with("linux-image-"))
    };
    match changes.iter().find(gone) {
        Some(change) => Err(format!(
            "Removing this would also remove {}, which the system needs. Nothing changed.",
            change.name
        )),
        None => Ok(()),
    }
}

/// Removes what the person agreed to and nothing else.
pub fn remove_package(plan: &Plan) -> Result<(), String> {
    // Other software may have changed while the question was open.
    let now = simulate(&plan.package)?;
    if !now.iter().all(|change| plan.changes.contains(change)) {
        return Err("What would be removed has changed. Look at it again.".into());
    }
    packages::transaction(
        "RemovePackages",
        &(ONLY_TRUSTED, &[plan.package.as_str()][..], true, false),
        |_| {},
    )
    .map_err(reason)
}

/// The person's own files of the app stay.
pub fn remove_flatpak(id: &str, own: bool) -> Result<(), String> {
    let known = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    if id.is_empty() || id.starts_with('-') || !id.chars().all(known) {
        return Err("This app has a name that cannot be used.".into());
    }
    let place = if own { "--user" } else { "--system" };
    packages::install_with(
        "flatpak",
        &["uninstall", place, "--noninteractive", "--", id],
    )
    .map_err(reason)
}

/// Moves the launcher to the Trash, so it can be put back.
pub fn remove_launcher(path: &Path) -> Result<(), String> {
    let file = path
        .to_str()
        .ok_or("This app has a name that cannot be used.")?;
    control::run("gio", &["trash", "--", file], QUICK)
        .map(drop)
        .map_err(|_| "The launcher could not be moved to the Trash.".into())
}

fn reason(failure: Failure) -> String {
    match failure {
        Failure::Busy => {
            "Another program is installing software. Try again when it is done.".into()
        }
        Failure::Other(text) => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Environment {
        Environment {
            desktops: vec!["X-Cinnamon".into()],
            locales: vec!["sv".into()],
            path: vec!["/bin".into()],
        }
    }

    #[test]
    fn one_choice_covers_every_type_the_app_can_open() {
        assert_eq!(
            covered(
                &["image/jpeg", "image/"],
                "image/png;text/plain;image/jpeg;"
            ),
            ["image/jpeg", "image/png"]
        );
        assert_eq!(
            covered(&["application/pdf"], "application/pdfx;"),
            ["application/pdf"]
        );
    }

    #[test]
    fn startup_files_follow_the_desktop_and_the_switches() {
        let read = |body: &str| {
            startup_from(
                &format!("[Desktop Entry]\n{body}"),
                "a.desktop",
                true,
                &env(),
            )
        };
        let found = read("Name=A\nName[sv]=Å\nExec=run --it\nX-GNOME-Autostart-Delay=5").unwrap();
        assert_eq!(
            (
                found.name.as_str(),
                found.detail.as_str(),
                found.on,
                found.delay
            ),
            ("Å", "run --it", true, 5)
        );
        assert!(!read("Exec=a\nHidden=true").unwrap().on);
        assert!(!read("Exec=a\nX-GNOME-Autostart-enabled=false").unwrap().on);
        for other in ["NoDisplay=true", "OnlyShowIn=KDE;", "NotShowIn=X-Cinnamon;"] {
            assert_eq!(read(&format!("Exec=a\n{other}")), None, "{other}");
        }
        assert!(read("Exec=a\nOnlyShowIn=GNOME;X-Cinnamon;").is_some());
    }

    #[test]
    fn a_value_changes_only_in_the_main_group() {
        let text = "[Desktop Entry]\nName=A\nHidden=true\n[Desktop Action x]\nHidden=true\n";
        assert_eq!(
            with_key(text, "Hidden", "false"),
            "[Desktop Entry]\nName=A\nHidden=false\n[Desktop Action x]\nHidden=true\n"
        );
        assert_eq!(
            with_key(text, "X", "1"),
            "[Desktop Entry]\nName=A\nHidden=true\nX=1\n[Desktop Action x]\nHidden=true\n"
        );
        assert_eq!(
            with_key("[Desktop Entry]", "X", "1"),
            "[Desktop Entry]\nX=1\n"
        );
    }

    #[test]
    fn a_typed_command_runs_as_typed() {
        let text = command_text(" Notes ", r#"sh -c "echo 100% \$HOME""#).unwrap();
        let entry = desktop_entry::parse(&text, "", Path::new("/"), &env()).unwrap();
        assert_eq!(entry.name, "Notes");
        assert_eq!(
            desktop_entry::command_line(&entry).unwrap(),
            ["sh", "-c", "echo 100% $HOME"]
        );
        assert!(command_text("a", "b\nExec=c").is_err());
        assert!(command_text("", "b").is_err());
        assert!(startup_name("../a.desktop").is_err());
        assert!(startup_name(".a.desktop").is_err());
    }

    #[test]
    fn where_an_app_came_from_follows_its_folder() {
        let own = Some(Path::new("/home/me/.local/share"));
        let from = |path: &str| source(Path::new(path), "org.a.B", own);
        let flatpak = |own| Source::Flatpak {
            id: "org.a.B".into(),
            own,
        };
        assert_eq!(from("/usr/share/applications/a.desktop"), Source::System);
        assert_eq!(
            from("/var/lib/flatpak/exports/share/applications/a.desktop"),
            flatpak(false)
        );
        assert_eq!(
            from("/home/me/.local/share/flatpak/exports/share/applications/a.desktop"),
            flatpak(true)
        );
        assert_eq!(
            from("/home/me/.local/share/applications/a.desktop"),
            Source::Launcher
        );
        assert_eq!(
            from("/var/lib/snapd/desktop/applications/a.desktop"),
            Source::Other
        );
    }

    #[test]
    fn needed_parts_are_never_removed() {
        let gone = |name: &str| itself(&format!("{name};1;amd64;installed"));
        assert!(allowed(&[gone("xed")]).is_ok());
        assert!(allowed(&[gone("xed"), gone("cinnamon")]).is_err());
        assert!(allowed(&[gone("linux-image-7.0.0-44-generic")]).is_err());
        assert!(remove_flatpak("--all", true).is_err());
    }

    /// Only asks. Nothing is removed.
    #[test]
    #[ignore = "asks this computer's package service"]
    fn a_removal_is_planned_on_this_computer() {
        let file = std::env::var("APP_FILE").unwrap();
        println!("{:#?}", plan(Path::new(&file)));
    }
}
