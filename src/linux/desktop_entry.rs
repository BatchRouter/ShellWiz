//! `.desktop` files: reading them, their command lines and which one owns a window.
//! Follows the freedesktop Desktop Entry specification.
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_DEPTH: usize = 4;
const CHECK_EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DesktopEntry {
    /// The file name, with `-` for each folder below `applications`.
    pub id: String,
    pub path: PathBuf,
    pub name: String,
    pub exec: String,
    pub icon: String,
    pub wm_class: String,
    pub working_dir: String,
    pub terminal: bool,
    /// Belongs in menus. Hidden helpers can still own windows.
    pub shown: bool,
    /// The program that `Exec` runs, without its folder.
    pub program: String,
    /// The program file, when it is installed.
    pub binary: Option<PathBuf>,
    /// `Exec` passes its own arguments, so it is a variant of the program.
    pub has_arguments: bool,
}

/// What decides how an entry reads for this person.
pub struct Environment {
    pub desktops: Vec<String>,
    pub locales: Vec<String>,
    pub path: Vec<PathBuf>,
}

impl Environment {
    pub fn current() -> Self {
        let value = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
        let locale = value("LC_ALL")
            .or_else(|| value("LC_MESSAGES"))
            .or_else(|| value("LANG"))
            .unwrap_or_default();
        Self {
            desktops: value("XDG_CURRENT_DESKTOP")
                .map(|list| list.split(':').map(str::to_owned).collect())
                .unwrap_or_default(),
            locales: locales(&locale),
            path: std::env::var_os("PATH")
                .map(|path| std::env::split_paths(&path).collect())
                .unwrap_or_default(),
        }
    }
}

/// The keys to try for a localized value, best first.
fn locales(locale: &str) -> Vec<String> {
    let (rest, modifier) = locale.split_once('@').unwrap_or((locale, ""));
    let language_country = rest.split('.').next().unwrap_or_default();
    if matches!(language_country, "" | "C" | "POSIX") {
        return Vec::new();
    }
    let language = language_country.split('_').next().unwrap_or_default();
    let mut keys = Vec::new();
    for name in [language_country, language] {
        if !modifier.is_empty() {
            keys.push(format!("{name}@{modifier}"));
        }
        keys.push(name.to_owned());
    }
    keys.dedup();
    keys
}

/// The string escapes every value may use.
pub fn unescape(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            text.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => text.push(' '),
            Some('n') => text.push('\n'),
            Some('t') => text.push('\t'),
            Some('r') => text.push('\r'),
            Some('\\') => text.push('\\'),
            Some(other) => text.extend(['\\', other]),
            None => text.push('\\'),
        }
    }
    text
}

/// A task of its own that an app offers, such as a new private window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppTask {
    pub id: String,
    pub name: String,
    pub exec: String,
}

/// The `Desktop Action` groups that the main group lists, in that order.
pub fn actions(text: &str, env: &Environment) -> Vec<AppTask> {
    let listed = keys(text).get("Actions").copied().unwrap_or_default();
    listed
        .split(';')
        .filter(|id| !id.is_empty())
        .filter_map(|id| {
            let group = group(text, &format!("[Desktop Action {id}]"));
            let value = |key: &str| unescape(group.get(key).copied().unwrap_or_default());
            let name = env
                .locales
                .iter()
                .map(|locale| value(&format!("Name[{locale}]")))
                .find(|name| !name.is_empty())
                .unwrap_or_else(|| value("Name"));
            let exec = value("Exec");
            (!name.trim().is_empty() && !exec.trim().is_empty()).then(|| AppTask {
                id: id.to_owned(),
                name: name.trim().to_owned(),
                exec,
            })
        })
        .collect()
}

/// The values of the main group, as they are written.
pub fn keys(text: &str) -> HashMap<&str, &str> {
    group(text, "[Desktop Entry]")
}

/// The values of the first group with this heading.
fn group<'a>(text: &'a str, heading: &str) -> HashMap<&'a str, &'a str> {
    let mut keys = HashMap::new();
    let mut in_group = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            // The group ends where the next one starts.
            if in_group {
                break;
            }
            in_group = line == heading;
        } else if in_group
            && !line.starts_with('#')
            && let Some((key, value)) = line.split_once('=')
        {
            keys.entry(key.trim_end()).or_insert(value.trim_start());
        }
    }
    keys
}

/// `None` for anything that is not a usable application, including entries
/// that are deleted (`Hidden`) or not installed (`TryExec`).
pub fn parse(text: &str, id: &str, path: &Path, env: &Environment) -> Option<DesktopEntry> {
    let keys = keys(text);
    let raw = |key: &str| keys.get(key).copied().unwrap_or_default();
    let value = |key: &str| unescape(raw(key));
    let yes = |key: &str| raw(key) == "true";
    let listed = |key: &str| {
        raw(key)
            .split(';')
            .any(|name| env.desktops.iter().any(|desktop| desktop == name))
    };
    if raw("Type") != "Application" || yes("Hidden") {
        return None;
    }
    let try_exec = value("TryExec");
    if !try_exec.is_empty() && find_program(&try_exec, &env.path).is_none() {
        return None;
    }
    let name = env
        .locales
        .iter()
        .map(|locale| value(&format!("Name[{locale}]")))
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| value("Name"));
    let exec = value("Exec");
    if name.trim().is_empty() || exec.trim().is_empty() {
        return None;
    }
    let mut entry = DesktopEntry {
        id: id.to_owned(),
        path: path.to_owned(),
        name: name.trim().to_owned(),
        icon: value("Icon"),
        wm_class: value("StartupWMClass"),
        working_dir: value("Path"),
        terminal: yes("Terminal"),
        shown: !yes("NoDisplay")
            && !listed("NotShowIn")
            && (raw("OnlyShowIn").is_empty() || listed("OnlyShowIn")),
        exec,
        ..Default::default()
    };
    let arguments = command_line(&entry).ok()?;
    let mut rest = arguments.iter();
    let program = started(&mut rest)?;
    let flatpak = value("X-Flatpak");
    if file_name(program) == "flatpak" && !flatpak.is_empty() {
        entry.program = flatpak;
        // The sandbox arguments belong to the launcher, not the app.
    } else {
        entry.program = file_name(program).to_owned();
        entry.binary = find_program(program, &env.path).and_then(|p| fs::canonicalize(p).ok());
        entry.has_arguments = rest.any(|a| !a.starts_with("@@"));
    }
    Some(entry)
}

/// The program a command line starts, past `env` and its settings. `rest` is
/// left with the program's own arguments.
pub fn started<'a>(rest: &mut std::slice::Iter<'a, String>) -> Option<&'a str> {
    let program = rest.next()?.as_str();
    if file_name(program) != "env" {
        return Some(program);
    }
    let real = rest.find(|a| !a.contains('=') && !a.starts_with('-'));
    Some(real.map_or(program, String::as_str))
}

fn file_name(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
}

/// Reads one file again, so a launch uses what is on disk now.
pub fn read(path: &Path, id: &str, env: &Environment) -> Option<DesktopEntry> {
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_FILE_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    parse(&text, id, path, env)
}

/// A program name from `PATH`, or a full path, if it can be run.
pub fn find_program(name: &str, path: &[PathBuf]) -> Option<PathBuf> {
    let runnable = |file: &Path| {
        fs::metadata(file)
            .is_ok_and(|data| data.is_file() && data.permissions().mode() & 0o111 != 0)
    };
    if name.contains('/') {
        let file = PathBuf::from(name);
        return (file.is_absolute() && runnable(&file)).then_some(file);
    }
    path.iter()
        .map(|folder| folder.join(name))
        .find(|file| runnable(file))
}

/// Splits `Exec` without a shell. The flag marks arguments that used quotes.
fn split(exec: &str) -> Result<Vec<(String, bool)>, String> {
    let broken = || "The app's command line has an unfinished quote.".to_owned();
    let mut arguments = Vec::new();
    let mut current: Option<(String, bool)> = None;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        if matches!(c, ' ' | '\t' | '\n') {
            arguments.extend(current.take());
            continue;
        }
        let (text, quoted) = current.get_or_insert_default();
        match c {
            '"' => {
                *quoted = true;
                loop {
                    match chars.next().ok_or_else(broken)? {
                        '"' => break,
                        '\\' => {
                            if let Some(&next) = chars.peek()
                                && matches!(next, '"' | '`' | '$' | '\\')
                            {
                                text.push(next);
                                chars.next();
                            } else {
                                text.push('\\');
                            }
                        }
                        other => text.push(other),
                    }
                }
            }
            // Not in the specification, but other desktops accept it and some files use it.
            '\'' => {
                *quoted = true;
                loop {
                    match chars.next().ok_or_else(broken)? {
                        '\'' => break,
                        other => text.push(other),
                    }
                }
            }
            '\\' => text.push(chars.next().ok_or_else(broken)?),
            other => text.push(other),
        }
    }
    arguments.extend(current);
    Ok(arguments)
}

/// The program and arguments for starting an entry without any files.
pub fn command_line(entry: &DesktopEntry) -> Result<Vec<String>, String> {
    expand(entry, &[])
}

/// `Exec` with its field codes filled in. A quoted code takes no file, so a
/// name never reaches the script of a shell.
fn expand(entry: &DesktopEntry, files: &[&str]) -> Result<Vec<String>, String> {
    let invalid = || "The app's command line is not valid.".to_owned();
    let mut command = Vec::new();
    for (argument, quoted) in split(&entry.exec)? {
        if !quoted && argument == "%i" {
            if !entry.icon.is_empty() {
                command.extend(["--icon".to_owned(), entry.icon.clone()]);
            }
            continue;
        }
        if !quoted && matches!(argument.as_str(), "%F" | "%U") {
            command.extend(files.iter().map(|file| (*file).to_owned()));
            continue;
        }
        let mut text = String::new();
        let mut removed = false;
        let mut chars = argument.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                text.push(c);
                continue;
            }
            match chars.next() {
                Some('%') => text.push('%'),
                Some('c') => text.push_str(&entry.name),
                Some('k') => text.push_str(&entry.path.to_string_lossy()),
                Some('f' | 'u') if !quoted && !files.is_empty() => text.push_str(files[0]),
                // Without a file these go away, as do the retired codes.
                Some('f' | 'F' | 'u' | 'U' | 'i' | 'd' | 'D' | 'n' | 'N' | 'v' | 'm') => {
                    removed = true;
                }
                // Quoted text often belongs to a script with its own percent signs.
                other if quoted => {
                    text.push('%');
                    text.extend(other);
                }
                _ => return Err(invalid()),
            }
        }
        if !(text.is_empty() && removed && !quoted) {
            command.push(text);
        }
    }
    if command.first().is_none_or(|program| program.contains('=')) {
        return Err(invalid());
    }
    Ok(command)
}

/// The command lines that open `files` in an entry: one, or one for each file
/// where the app takes only one. No shell reads them.
pub fn command_lines(entry: &DesktopEntry, files: &[PathBuf]) -> Result<Vec<Vec<String>>, String> {
    let cannot = || format!("{} cannot open files this way.", entry.name);
    let words = split(&entry.exec)?;
    let code = |wanted: &str| {
        words
            .iter()
            .any(|(word, quoted)| !quoted && word.contains(wanted))
    };
    let many = words
        .iter()
        .any(|(word, quoted)| !quoted && matches!(word.as_str(), "%F" | "%U"));
    if !many && !code("%f") && !code("%u") {
        return Err(cannot());
    }
    let names: Vec<&str> = files.iter().filter_map(|file| file.to_str()).collect();
    if names.len() != files.len() || names.is_empty() {
        return Err("This file has a name that cannot be passed on.".into());
    }
    let groups: Vec<&[&str]> = if many {
        vec![&names]
    } else {
        names.chunks(1).collect()
    };
    groups
        .into_iter()
        .map(|group| expand(entry, group))
        .collect()
}

/// The `applications` folders, most important first.
pub fn application_dirs() -> Vec<PathBuf> {
    super::data_dirs()
        .into_iter()
        .map(|folder| folder.join("applications"))
        .collect()
}

type Stamp = (PathBuf, Option<SystemTime>);

pub struct Index {
    /// One entry per desktop ID, in folder precedence and then name order.
    pub entries: Vec<DesktopEntry>,
    stamps: Vec<Stamp>,
}

fn modified(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).and_then(|data| data.modified()).ok()
}

impl Index {
    pub fn load(folders: &[PathBuf], env: &Environment) -> Self {
        let mut index = Self {
            entries: Vec::new(),
            stamps: Vec::new(),
        };
        let mut seen = HashSet::new();
        for root in folders {
            index.scan(root, root, env, &mut seen, 0);
        }
        index
    }

    fn scan(
        &mut self,
        root: &Path,
        folder: &Path,
        env: &Environment,
        seen: &mut HashSet<String>,
        depth: usize,
    ) {
        self.stamps.push((folder.to_owned(), modified(folder)));
        let Ok(children) = fs::read_dir(folder) else {
            return;
        };
        let mut children: Vec<_> = children.flatten().map(|child| child.path()).collect();
        children.sort_unstable();
        for path in children {
            if path.is_dir() {
                if depth < MAX_DEPTH {
                    self.scan(root, &path, env, seen, depth + 1);
                }
                continue;
            }
            if path.extension().is_none_or(|ext| ext != "desktop") {
                continue;
            }
            let Some(id) = path.strip_prefix(root).ok().and_then(Path::to_str) else {
                continue;
            };
            let id = id.replace('/', "-");
            if seen.contains(&id) {
                continue;
            }
            // A file that cannot be read must not hide a working one further down.
            let mut text = String::new();
            let readable = fs::File::open(&path)
                .and_then(|file| file.take(MAX_FILE_BYTES).read_to_string(&mut text))
                .is_ok();
            if !readable || !text.contains("[Desktop Entry]") {
                continue;
            }
            self.entries.extend(parse(&text, &id, &path, env));
            seen.insert(id);
        }
    }

    fn changed(&self) -> bool {
        self.stamps
            .iter()
            .any(|(path, stamp)| modified(path) != *stamp)
    }

    pub fn by_path(&self, path: &Path) -> Option<&DesktopEntry> {
        self.entries.iter().find(|entry| entry.path == path)
    }

    pub fn by_id(&self, id: &str) -> Option<&DesktopEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    /// The entry of a browser's web app, which shares the browser's class.
    pub fn for_instance(&self, instance: &str) -> Option<&DesktopEntry> {
        self.entries
            .iter()
            .find(|entry| !instance.is_empty() && entry.wm_class == instance)
    }

    /// The entry that owns a window, from its app ID or class and its program file.
    pub fn for_window(&self, app_id: &str, executable: Option<&Path>) -> Option<&DesktopEntry> {
        self.entries
            .iter()
            .filter_map(|entry| {
                let tier = match_tier(entry, app_id, executable)?;
                Some(((tier, !entry.shown, entry.has_arguments), entry))
            })
            // The first of equal matches has the highest folder precedence.
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, entry)| entry)
    }
}

/// Smaller is a surer match.
fn match_tier(entry: &DesktopEntry, app_id: &str, executable: Option<&Path>) -> Option<u8> {
    let same = |a: &str, b: &str| !a.is_empty() && a.to_lowercase() == b.to_lowercase();
    let last = |name: &str| name.rsplit('.').next().unwrap_or_default().to_owned();
    let stem = entry.id.strip_suffix(".desktop").unwrap_or(&entry.id);
    if !app_id.is_empty() {
        if entry.wm_class == app_id {
            return Some(0);
        }
        if same(&entry.wm_class, app_id) {
            return Some(1);
        }
        if same(stem, app_id) {
            return Some(2);
        }
        let reverse_dns = |name: &str| name.matches('.').count() >= 2;
        if (reverse_dns(stem) && same(&last(stem), app_id))
            || (reverse_dns(app_id) && same(&last(app_id), stem))
        {
            return Some(3);
        }
    }
    // A variant such as a web app must not claim every window of its browser.
    if entry.has_arguments {
        return None;
    }
    if same(&entry.program, app_id) {
        return Some(4);
    }
    let executable = executable?;
    let name = executable.file_name()?.to_str()?;
    // An upgraded program keeps running from a deleted file.
    let name = name.strip_suffix(" (deleted)").unwrap_or(name);
    // These run many unrelated apps.
    let shared = [
        "sh", "bash", "dash", "env", "perl", "ruby", "java", "node", "electron", "flatpak", "snap",
        "mono", "wine",
    ];
    if shared.contains(&name) || name.starts_with("python") || name.starts_with("wine") {
        return None;
    }
    (entry.binary.as_deref() == Some(executable) || entry.program == name).then_some(5)
}

/// The installed entries, read again only when an application folder changes.
pub fn index() -> Arc<Index> {
    static CACHE: Mutex<Option<(Instant, Arc<Index>)>> = Mutex::new(None);
    let mut cache = CACHE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((checked, index)) = cache.as_mut() {
        if checked.elapsed() < CHECK_EVERY {
            return index.clone();
        }
        *checked = Instant::now();
        if !index.changed() {
            return index.clone();
        }
        // A newly installed app usually brings an icon with it.
        super::icon_theme::forget();
    }
    let index = Arc::new(Index::load(&application_dirs(), &Environment::current()));
    *cache = Some((Instant::now(), index.clone()));
    index
}

#[cfg(test)]
#[path = "desktop_entry/tests.rs"]
mod tests;
