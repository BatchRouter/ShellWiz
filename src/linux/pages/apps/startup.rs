//! Apps that start at sign-in.

use super::*;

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
pub(super) fn startup_from(
    text: &str,
    file: &str,
    own: bool,
    env: &Environment,
) -> Option<Startup> {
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
pub(super) fn with_key(text: &str, key: &str, value: &str) -> String {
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
pub(super) fn startup_name(file: &str) -> Result<&str, String> {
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

pub(super) fn command_text(name: &str, command: &str) -> Result<String, String> {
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
