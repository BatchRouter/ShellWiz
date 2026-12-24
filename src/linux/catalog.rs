//! Installed apps, folders and file search.
#[path = "desktop_entry.rs"]
pub mod desktop_entry;
#[path = "icon_theme.rs"]
pub mod icon_theme;

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;

pub use crate::entry::{Entry, Kind};
use desktop_entry::{DesktopEntry, Environment, find_program};

const SEARCH_LIMIT: usize = 12;
const SEARCH_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_SEARCH_OUTPUT: u64 = 2 * 1024 * 1024;
/// `locate` also returns hidden files, so ask for more than will be shown.
const LOCATE_LIMIT: &str = "4000";

fn home() -> Option<PathBuf> {
    crate::native::absolute("HOME")
}

/// The XDG data folders, most important first. Flatpak and Snap export folders
/// are added for sessions that do not list them.
pub fn data_dirs() -> Vec<PathBuf> {
    let user = crate::native::absolute("XDG_DATA_HOME")
        .or_else(|| home().map(|home| home.join(".local/share")));
    let system = std::env::var_os("XDG_DATA_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let exports = [
        user.as_ref().map(|user| user.join("flatpak/exports/share")),
        Some("/var/lib/flatpak/exports/share".into()),
        Some("/var/lib/snapd/desktop".into()),
    ];
    let mut seen = HashSet::new();
    user.clone()
        .into_iter()
        .chain(std::env::split_paths(&system))
        .chain(exports.into_iter().flatten())
        .filter(|path| path.is_absolute() && seen.insert(path.components().collect::<PathBuf>()))
        .collect()
}

pub fn apps() -> Vec<Entry> {
    menu_entries(&desktop_entry::index().entries)
}

fn menu_entries(entries: &[DesktopEntry]) -> Vec<Entry> {
    // Some packages install the same launcher under two names.
    let mut seen = HashSet::new();
    let mut apps: Vec<_> = entries
        .iter()
        .filter(|entry| entry.shown && seen.insert((&entry.name, &entry.exec)))
        .map(app_entry)
        .collect();
    apps.sort_by_key(|entry| entry.label.to_lowercase());
    apps
}

fn app_entry(entry: &DesktopEntry) -> Entry {
    Entry {
        label: entry.name.clone(),
        path: entry.path.clone(),
        kind: Kind::App,
    }
}

/// TaskWiz, or the system monitor this desktop installs.
pub fn task_manager(apps: &[Entry]) -> Option<&Entry> {
    let app = |matches: &dyn Fn(&Entry) -> bool| {
        apps.iter()
            .find(|entry| entry.kind == Kind::App && matches(entry))
    };
    ["TaskWiz", "Task Manager"]
        .into_iter()
        .find_map(|name| app(&|entry| entry.label.eq_ignore_ascii_case(name)))
        .or_else(|| {
            [
                "gnome-system-monitor.desktop",
                "org.gnome.SystemMonitor.desktop",
                "org.kde.plasma-systemmonitor.desktop",
                "mate-system-monitor.desktop",
                "xfce4-taskmanager.desktop",
                "lxtask.desktop",
                "io.missioncenter.MissionCenter.desktop",
                "net.nokyan.Resources.desktop",
            ]
            .into_iter()
            .find_map(|id| app(&|entry| entry.path.file_name() == Some(OsStr::new(id))))
        })
}

/// Whether this app opens folders by default on this desktop.
pub fn is_file_manager(entry: &Entry) -> bool {
    mime_defaults().get("inode/directory").is_some_and(|ids| {
        ids.iter()
            .any(|id| entry.path.file_name() == Some(OsStr::new(id)))
    }) || FILE_MANAGERS
        .iter()
        .any(|id| entry.path.file_name() == Some(OsStr::new(id)))
}

const FILE_MANAGERS: [&str; 4] = [
    "nemo.desktop",
    "org.gnome.Nautilus.desktop",
    "org.kde.dolphin.desktop",
    "thunar.desktop",
];

/// The desktop's own choices and the usual apps, for a new profile's pins.
pub fn default_apps(apps: &[Entry]) -> Vec<Entry> {
    let index = desktop_entry::index();
    let defaults = mime_defaults();
    let installed = |id: &str| {
        let path = &index.by_id(id)?.path;
        apps.iter().find(|entry| &entry.path == path)
    };
    // What the person chose for a file type, then well known apps.
    let roles: [(&str, &[&str]); 6] = [
        (
            "x-scheme-handler/https",
            &[
                "firefox.desktop",
                "google-chrome.desktop",
                "chromium.desktop",
            ],
        ),
        ("inode/directory", &FILE_MANAGERS),
        (
            "",
            &[
                "org.gnome.Terminal.desktop",
                "org.gnome.Ptyxis.desktop",
                "org.gnome.Console.desktop",
                "org.kde.konsole.desktop",
                "xfce4-terminal.desktop",
                "mate-terminal.desktop",
            ],
        ),
        (
            "text/plain",
            &[
                "org.x.editor.desktop",
                "xed.desktop",
                "org.gnome.TextEditor.desktop",
                "org.gnome.gedit.desktop",
                "org.kde.kate.desktop",
                "org.xfce.mousepad.desktop",
            ],
        ),
        (
            "",
            &["org.gnome.Calculator.desktop", "org.kde.kcalc.desktop"],
        ),
        (
            "",
            &[
                "cinnamon-settings.desktop",
                "org.gnome.Settings.desktop",
                "systemsettings.desktop",
                "xfce-settings-manager.desktop",
            ],
        ),
    ];
    let mut found: Vec<Entry> = Vec::new();
    let chosen = roles.into_iter().filter_map(|(mime, known)| {
        defaults
            .get(mime)
            .into_iter()
            .flatten()
            .map(String::as_str)
            .chain(known.iter().copied())
            .find_map(installed)
    });
    for app in chosen.chain(task_manager(apps)) {
        if !found.contains(app) {
            found.push(app.clone());
        }
    }
    found
}

/// `[Default Applications]` from every `mimeapps.list`, most important first.
fn mime_defaults() -> HashMap<String, Vec<String>> {
    let mut names: Vec<_> = Environment::current()
        .desktops
        .iter()
        .map(|desktop| format!("{}-mimeapps.list", desktop.to_lowercase()))
        .collect();
    names.push("mimeapps.list".into());
    let config = std::env::var_os("XDG_CONFIG_DIRS")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "/etc/xdg".into());
    let folders = crate::native::settings_base()
        .into_iter()
        .chain(std::env::split_paths(&config))
        .chain(desktop_entry::application_dirs());
    let mut defaults = HashMap::new();
    for folder in folders {
        for name in &names {
            if let Ok(text) = std::fs::read_to_string(folder.join(name)) {
                add_defaults(&text, &mut defaults);
            }
        }
    }
    defaults
}

fn add_defaults(text: &str, defaults: &mut HashMap<String, Vec<String>>) {
    let mut wanted = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            wanted = line == "[Default Applications]";
        } else if wanted && let Some((mime, ids)) = line.split_once('=') {
            defaults.entry(mime.trim().to_owned()).or_default().extend(
                ids.split(';')
                    .map(str::trim)
                    .filter(|id| !id.is_empty())
                    .map(str::to_owned),
            );
        }
    }
}

pub fn places() -> Vec<Entry> {
    let Some(home) = home() else {
        return Vec::new();
    };
    let config = crate::native::settings_base()
        .and_then(|folder| std::fs::read_to_string(folder.join("user-dirs.dirs")).ok())
        .unwrap_or_default();
    user_folders(&config, &home)
        .into_iter()
        .filter(|(_, path)| path.is_dir())
        .map(|(label, path)| Entry {
            label: label.to_owned(),
            path,
            kind: Kind::Folder,
        })
        .collect()
}

/// Home and the user folders, which may have translated names on disk.
fn user_folders(config: &str, home: &Path) -> Vec<(&'static str, PathBuf)> {
    let mut folders = vec![("Home", home.to_owned())];
    for (label, key) in [
        ("Desktop", "XDG_DESKTOP_DIR"),
        ("Documents", "XDG_DOCUMENTS_DIR"),
        ("Downloads", "XDG_DOWNLOAD_DIR"),
        ("Pictures", "XDG_PICTURES_DIR"),
        ("Music", "XDG_MUSIC_DIR"),
        ("Videos", "XDG_VIDEOS_DIR"),
    ] {
        let configured = config.lines().find_map(|line| {
            let value = line.trim().strip_prefix(key)?.strip_prefix('=')?;
            let value = value
                .strip_prefix('"')?
                .strip_suffix('"')?
                .replace('\\', "");
            match value.strip_prefix("$HOME") {
                Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
                None => Path::new(&value).is_absolute().then(|| value.into()),
            }
        });
        let path = configured.unwrap_or_else(|| home.join(label));
        // A folder set to Home itself is turned off.
        if path.components().ne(home.components()) {
            folders.push((label, path));
        }
    }
    folders
}

pub fn launch(entry: &Entry) -> Result<(), String> {
    if !valid_path(entry) {
        return Err("The selected item has an invalid path.".into());
    }
    if entry.kind != Kind::App {
        return open(&entry.path);
    }
    if entry.path.extension().is_none_or(|ext| ext != "desktop") {
        return start(Command::new(&entry.path), &entry.label).map(drop);
    }
    let env = Environment::current();
    let desktop = desktop_entry::read(&entry.path, "", &env).ok_or_else(|| {
        format!(
            "{} is no longer installed, or its launcher is broken.",
            entry.label
        )
    })?;
    let line = launch_line(&desktop, &env.path)?;
    let mut command = Command::new(&line[0]);
    command.args(&line[1..]);
    if let Some(folder) = [Some(PathBuf::from(&desktop.working_dir)), home()]
        .into_iter()
        .flatten()
        .find(|folder| folder.is_absolute() && folder.is_dir())
    {
        command.current_dir(folder);
    }
    start(command, &entry.label).map(drop)
}

/// The full program path and arguments, inside a terminal when the app needs one.
fn launch_line(desktop: &DesktopEntry, path: &[PathBuf]) -> Result<Vec<String>, String> {
    let name = &desktop.name;
    let mut line = desktop_entry::command_line(desktop)?;
    let program = find_program(&line[0], path).ok_or_else(|| {
        let missing = line[0].rsplit('/').next().unwrap_or_default();
        format!("{name} could not start. The program “{missing}” is not installed.")
    })?;
    line[0] = program.to_string_lossy().into_owned();
    if desktop.terminal {
        let mut terminal = terminal(path)
            .ok_or_else(|| format!("{name} needs a terminal, and none was found."))?;
        terminal.append(&mut line);
        line = terminal;
    }
    Ok(line)
}

/// Where Cinnamon and its relatives keep the terminal that was chosen.
pub const TERMINAL: &str = "org.cinnamon.desktop.default-applications.terminal";

/// The command that runs another command in a terminal window. The program
/// alone opens an empty one.
pub fn terminal(path: &[PathBuf]) -> Option<Vec<String>> {
    let known: [(&str, &[&str]); 9] = [
        ("xdg-terminal-exec", &[]),
        ("x-terminal-emulator", &["-e"]),
        ("gnome-terminal", &["--"]),
        ("konsole", &["-e"]),
        ("xfce4-terminal", &["-x"]),
        ("mate-terminal", &["-x"]),
        ("kitty", &[]),
        ("alacritty", &["-e"]),
        ("xterm", &["-e"]),
    ];
    let line = |program: &str, arguments: &[&str]| {
        let program = find_program(program, path)?;
        let mut line = vec![program.to_string_lossy().into_owned()];
        line.extend(arguments.iter().map(|a| a.to_string()));
        Some(line)
    };
    let chosen = setting(TERMINAL, "exec").and_then(|program| {
        line(
            &program,
            &[&setting(TERMINAL, "exec-arg").unwrap_or_default()],
        )
    });
    chosen
        .map(|mut line| {
            line.retain(|part| !part.is_empty());
            line
        })
        .or_else(|| {
            known
                .iter()
                .find_map(|(program, arguments)| line(program, arguments))
        })
}

/// A text from the desktop's settings. `None` when it is empty or not there.
fn setting(schema: &str, key: &str) -> Option<String> {
    let mut command = Command::new("gsettings");
    command.args(["get", schema, key]);
    let output = run(command, Duration::from_secs(1), 4096, || false).ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim().trim_matches('\'');
    (output.code == Some(0) && !text.is_empty()).then(|| text.to_owned())
}

/// Launchers that open this type of file, the usual one first, and whether
/// there is a usual one.
pub fn apps_for_type(mime: &str) -> (bool, Vec<String>) {
    let mut command = Command::new("gio");
    command.args(["mime", mime]).env("LC_ALL", "C.UTF-8");
    run(command, Duration::from_secs(5), 256 * 1024, || false)
        .map(|output| parse_apps(&String::from_utf8_lossy(&output.stdout)))
        .unwrap_or_default()
}

fn parse_apps(text: &str) -> (bool, Vec<String>) {
    let mut apps: Vec<String> = Vec::new();
    let mut usual = false;
    for line in text.lines() {
        let id = if line.starts_with(char::is_whitespace) {
            line.trim()
        } else if let Some((_, id)) = line.rsplit_once(": ") {
            usual |= apps.is_empty();
            id.trim()
        } else {
            continue;
        };
        if id.ends_with(".desktop") && !apps.iter().any(|known| known == id) {
            apps.push(id.to_owned());
        }
    }
    (usual && !apps.is_empty(), apps)
}

/// Starts a program that keeps running when ShellWiz stops. The returned
/// receiver reports how it ended. Waiting on it also prevents zombies.
fn start(mut command: Command, label: &str) -> Result<Receiver<Option<i32>>, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // A stale token would let the new app take focus from the wrong click.
        .env_remove("DESKTOP_STARTUP_ID")
        .env_remove("XDG_ACTIVATION_TOKEN");
    // Its own session: signals for ShellWiz's terminal or group miss it.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("{label} could not start: {error}."))?;
    let (ended, result) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("shellwiz-child".into())
        .spawn(move || {
            let _ = ended.send(child.wait().ok().and_then(|status| status.code()));
        })
        .map_err(|error| format!("Could not watch {label}: {error}."))?;
    Ok(result)
}

/// Starts one of the Wiz programs so that it outlives the taskbar.
pub fn detach(command: Command) -> Result<(), String> {
    start(command, "FileWiz").map(drop)
}

/// Folders and files open in the person's default app.
fn open(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err("The selected item no longer exists.".into());
    }
    let opener = find_program("xdg-open", &Environment::current().path)
        .ok_or("Opening files needs xdg-open, which is not installed.")?;
    let mut command = Command::new(opener);
    command.arg(path);
    // It fails quickly when nothing can open the item. It can also keep running
    // as the app itself, which is success.
    match start(command, "xdg-open")?.recv_timeout(Duration::from_secs(2)) {
        Ok(Some(0)) | Err(_) => Ok(()),
        Ok(Some(3)) => Err("No app is set up to open this item.".into()),
        Ok(_) => Err("Linux could not open the selected item.".into()),
    }
}

struct Output {
    code: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Reads on a thread, so a full pipe never blocks the program.
fn collect(pipe: impl Read + Send + 'static, limit: u64) -> Receiver<Vec<u8>> {
    let (send, receive) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.take(limit + 1).read_to_end(&mut bytes);
        let _ = send.send(bytes);
    });
    receive
}

/// Runs a short command with a time and output limit.
fn run(
    mut command: Command,
    timeout: Duration,
    limit: u64,
    superseded: impl Fn() -> bool,
) -> Result<Output, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start the program ({error})."))?;
    let stdout = collect(child.stdout.take().expect("stdout is piped"), limit);
    let stderr = collect(child.stderr.take().expect("stderr is piped"), 4096);
    let deadline = Instant::now() + timeout;
    let status = loop {
        let stop = if superseded() {
            "Search superseded"
        } else if Instant::now() >= deadline {
            "The program took too long."
        } else {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                }
                Err(_) => "Could not wait for the program.",
            }
        };
        let _ = child.kill();
        let _ = child.wait();
        return Err(stop.into());
    };
    let read = |from: Receiver<Vec<u8>>| {
        from.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| "The program's output did not arrive in time.".to_owned())
    };
    let stdout = read(stdout)?;
    if stdout.len() as u64 > limit {
        return Err("The program returned too much data.".into());
    }
    Ok(Output {
        code: status.code(),
        stdout,
        stderr: read(stderr)?,
    })
}

enum Search {
    Wiz(PathBuf),
    Locate(PathBuf),
}

fn search_tool() -> Option<Search> {
    let path = Environment::current().path;
    find_program("srw", &path).map(Search::Wiz).or_else(|| {
        ["plocate", "locate"]
            .iter()
            .find_map(|name| find_program(name, &path))
            .map(Search::Locate)
    })
}

pub fn file_search_available() -> bool {
    search_tool().is_some()
}

pub fn search_files(query: &str, superseded: impl Fn() -> bool) -> Result<Vec<Entry>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    match search_tool().ok_or("Neither SearchWiz nor locate is installed.")? {
        Search::Wiz(program) => {
            let limit = SEARCH_LIMIT.to_string();
            let mut command = Command::new(program);
            command.args(["--json", "search", "--limit", &limit, "--", query]);
            let output = run(command, SEARCH_TIMEOUT, MAX_SEARCH_OUTPUT, superseded)?;
            if output.code != Some(0) {
                return Err("SearchWiz could not search its index.".into());
            }
            parse_search_results(&output.stdout)
        }
        Search::Locate(program) => {
            let mut command = Command::new(program);
            command
                .args(["-i", "-b", "-0", "-l", LOCATE_LIMIT, "--"])
                .arg(locate_pattern(query));
            let output = run(command, SEARCH_TIMEOUT, MAX_SEARCH_OUTPUT, superseded)?;
            // It also exits with 1 when nothing matches, but then says nothing.
            let empty = output.code == Some(1) && output.stderr.is_empty();
            if output.code != Some(0) && !empty {
                return Err("The file index could not be searched.".into());
            }
            Ok(locate_results(&output.stdout, home().as_deref()))
        }
    }
}

/// Glob characters are part of the name being searched for.
fn locate_pattern(query: &str) -> String {
    if !query.contains(['*', '?', '[', '\\']) {
        return query.to_owned();
    }
    let mut pattern = String::from("*");
    for c in query.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('*');
    pattern
}

/// Hidden files and caches are noise in Start.
fn is_noise(path: &[u8]) -> bool {
    path.split(|&byte| byte == b'/').any(|part| {
        part.starts_with(b".")
            || part.eq_ignore_ascii_case(b"cache")
            || matches!(part, b"caches" | b"node_modules" | b"__pycache__")
    })
}

/// The person's own files first, the ones near the top before deep ones.
fn locate_results(output: &[u8], home: Option<&Path>) -> Vec<Entry> {
    let mut paths: Vec<_> = output
        .split(|&byte| byte == 0)
        .filter(|path| path.starts_with(b"/") && !is_noise(path))
        .map(|path| PathBuf::from(OsString::from_vec(path.to_vec())))
        .collect();
    paths.sort_by_cached_key(|path| {
        (
            !home.is_some_and(|home| path.starts_with(home)),
            path.components().count(),
            path.as_os_str().len(),
        )
    });
    paths
        .into_iter()
        // The index can list files that are gone.
        .filter_map(|path| {
            let kind = if std::fs::metadata(&path).ok()?.is_dir() {
                Kind::Folder
            } else {
                Kind::File
            };
            Some(found(path, kind))
        })
        .take(SEARCH_LIMIT)
        .collect()
}

fn found(path: PathBuf, kind: Kind) -> Entry {
    Entry {
        label: path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned(),
        path,
        kind,
    }
}

#[derive(Deserialize)]
struct SearchResponse {
    results: Vec<SearchResult>,
}

#[derive(Deserialize)]
struct SearchResult {
    kind: String,
    path: PathBuf,
}

fn parse_search_results(output: &[u8]) -> Result<Vec<Entry>, String> {
    let response: SearchResponse =
        serde_json::from_slice(output).map_err(|_| "SearchWiz returned invalid search results.")?;
    let mut seen = HashSet::new();
    Ok(response
        .results
        .into_iter()
        .filter_map(|hit| {
            let kind = match hit.kind.as_str() {
                "directory" => Kind::Folder,
                "file" => Kind::File,
                _ => return None,
            };
            let valid = hit.path.is_absolute()
                && !hit.path.as_os_str().as_bytes().contains(&0)
                && seen.insert(hit.path.clone());
            valid.then(|| found(hit.path, kind))
        })
        .take(SEARCH_LIMIT)
        .collect())
}

pub fn valid_path(entry: &Entry) -> bool {
    entry.path.is_absolute()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(label: &str, path: &str) -> Entry {
        Entry {
            label: label.into(),
            path: path.into(),
            kind: Kind::App,
        }
    }

    #[test]
    fn task_manager_prefers_taskwiz_then_the_system_monitor() {
        let monitor = app("System Monitor", "/a/org.gnome.SystemMonitor.desktop");
        let mut apps = vec![app("Editor", "/a/xed.desktop"), monitor.clone()];
        assert_eq!(task_manager(&apps), Some(&monitor));
        apps.push(app("TaskWiz", "/a/taskwiz.desktop"));
        assert_eq!(task_manager(&apps).unwrap().label, "TaskWiz");
        assert!(task_manager(&apps[..1]).is_none());
    }

    #[test]
    fn menu_entries_skip_hidden_helpers_and_exact_copies() {
        let entry = |id: &str, name: &str, shown| DesktopEntry {
            path: id.into(),
            name: name.into(),
            exec: "run".into(),
            shown,
            ..Default::default()
        };
        let apps = menu_entries(&[
            entry("/z", "zed", true),
            entry("/h", "Helper", false),
            entry("/a", "Alpha", true),
            entry("/b", "Alpha", true),
        ]);
        let labels: Vec<_> = apps.iter().map(|a| a.label.as_str()).collect();
        assert_eq!(labels, ["Alpha", "zed"]);
    }

    #[test]
    fn launching_reports_a_missing_program() {
        let entry = |exec: &str| DesktopEntry {
            name: "Tool".into(),
            exec: exec.into(),
            ..Default::default()
        };
        let path = [PathBuf::from("/bin")];
        assert_eq!(
            launch_line(&entry("/opt/gone/tool %U"), &path).unwrap_err(),
            "Tool could not start. The program “tool” is not installed."
        );
        let line = launch_line(&entry("sh -c true"), &path).unwrap();
        assert_eq!(line, ["/bin/sh", "-c", "true"]);
    }

    #[test]
    fn started_programs_get_their_own_session() {
        let mut command = Command::new("sh");
        // The session ID in /proc equals the process ID for a session leader.
        command.args(["-c", "read -r a b c d e f rest </proc/$$/stat; [ $f = $$ ]"]);
        let ended = start(command, "sh").unwrap();
        assert_eq!(ended.recv_timeout(Duration::from_secs(5)), Ok(Some(0)));
    }

    #[test]
    fn user_folders_keep_their_names_on_disk() {
        let config = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Skrivbord\"\nXDG_MUSIC_DIR=\"$HOME/\"\nXDG_VIDEOS_DIR=\"/data/video\"\n";
        let folders = user_folders(config, Path::new("/h"));
        let of = |label| folders.iter().find(|f| f.0 == label).map(|f| f.1.clone());
        assert_eq!(of("Desktop"), Some("/h/Skrivbord".into()));
        assert_eq!(of("Documents"), Some("/h/Documents".into()));
        assert_eq!(of("Videos"), Some("/data/video".into()));
        assert_eq!(of("Music"), None);
    }

    #[test]
    fn default_applications_keep_their_order() {
        let mut defaults = HashMap::new();
        add_defaults(
            "[Added Associations]\ntext/plain=no.desktop\n[Default Applications]\ntext/plain=one.desktop;two.desktop;\n",
            &mut defaults,
        );
        add_defaults(
            "[Default Applications]\ntext/plain=three.desktop",
            &mut defaults,
        );
        assert_eq!(
            defaults["text/plain"],
            ["one.desktop", "two.desktop", "three.desktop"]
        );
    }

    #[test]
    fn search_output_is_filtered() {
        let results = parse_search_results(
            br#"{"results":[{"kind":"file","path":"/a/b.txt"},{"kind":"file","path":"rel"},{"kind":"other","path":"/x"},{"kind":"directory","path":"/a"},{"kind":"file","path":"/a/b.txt"}]}"#,
        )
        .unwrap();
        let labels: Vec<_> = results.iter().map(|e| (e.label.as_str(), e.kind)).collect();
        assert_eq!(labels, [("b.txt", Kind::File), ("a", Kind::Folder)]);
        assert!(parse_search_results(b"no").is_err());
        for noisy in [
            "/h/.config/a",
            "/h/x/.hidden",
            "/var/cache/a",
            "/h/p/node_modules/a",
        ] {
            assert!(is_noise(noisy.as_bytes()), "{noisy}");
        }
        assert!(!is_noise(b"/h/Documents/cache notes.txt"));
        assert_eq!(locate_pattern("report"), "report");
        assert_eq!(locate_pattern("a[1]"), r"*a\[1\]*");
    }

    #[test]
    fn apps_for_a_type_are_read_with_the_usual_one_first() {
        let text = "Default application for “text/plain”: b.desktop\nRegistered applications:\n\ta.desktop\n\tb.desktop\nNo recommended applications\n";
        let ids = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        assert_eq!(parse_apps(text), (true, ids(&["b.desktop", "a.desktop"])));
        let text = "No default applications for “a/b”\nRegistered applications:\n\ta.desktop\n";
        assert_eq!(parse_apps(text), (false, ids(&["a.desktop"])));
        assert_eq!(
            parse_apps("No default applications for “a/b”\n"),
            (false, vec![])
        );
    }
}
