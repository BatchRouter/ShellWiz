//! The sign-in screen of LightDM with the Slick greeter.
//!
//! A broken file here can keep a person from signing in, so every value is
//! checked, the files are replaced whole and read back afterwards.
use crate::control;
use std::{
    collections::{BTreeMap, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    io::ErrorKind,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

pub use control::pick_file;

pub const PICTURES: &[&str] = &["*.jpg", "*.jpeg", "*.png"];
pub const LONGEST_DELAY: u32 = 600;
pub const POINTER_SIZES: (u32, u32) = (5, 50);
const LARGEST_FILE: usize = 60_000;
const LARGEST_PICTURE: u64 = 50_000_000;
const LAYOUTS: &str = "/usr/share/onboard/layouts";
const COPIES: &str = "/usr/local/share/backgrounds";

/// Values by their key in the files. No key is in both files.
pub type Values = BTreeMap<&'static str, String>;

/// Kept in `lightdm.conf`, with what applies when no file says anything.
const SEAT: [(&str, &str); 5] = [
    ("autologin-user", ""),
    ("autologin-user-timeout", "0"),
    ("greeter-hide-users", "false"),
    ("greeter-show-manual-login", "false"),
    ("allow-guest", "true"),
];

/// Kept in `slick-greeter.conf`. The installed defaults replace these.
const GREETER: [(&str, &str); 24] = [
    ("background", ""),
    ("background-color", "#000000"),
    ("stretch-background-across-monitors", "false"),
    ("draw-user-backgrounds", "true"),
    ("draw-grid", "true"),
    ("show-clock", "true"),
    ("clock-format", "%H:%M"),
    ("show-hostname", "true"),
    ("show-power", "true"),
    ("show-keyboard", "true"),
    ("show-a11y", "true"),
    ("show-quit", "true"),
    ("theme-name", "Adwaita"),
    ("icon-theme-name", "Adwaita"),
    ("cursor-theme-name", "Adwaita"),
    ("cursor-theme-size", "24"),
    ("content-align", "left"),
    ("logo", ""),
    ("other-monitors-logo", ""),
    ("only-on-monitor", "auto"),
    ("enable-hidpi", "auto"),
    ("activate-numlock", "false"),
    ("onscreen-keyboard-layout", ""),
    ("font-name", "Ubuntu 11"),
];

const PICTURE_KEYS: [&str; 3] = ["background", "logo", "other-monitors-logo"];

/// Runs as administrator. Arguments: the root (empty on a real system), then
/// for each file whether to write it, what it held and what it shall hold,
/// then pairs of a picture and the name of its copy.
const SCRIPT: &str = r#"
set -eu
umask 022
root=$1 greeter_write=$2 greeter_old=$3 greeter_new=$4 seat_write=$5 seat_old=$6 seat_new=$7
shift 7
folder=$root/etc/lightdm
greeter=$folder/slick-greeter.conf
seat=$folder/lightdm.conf
same() {
    if [ -e "$1" ]; then printf %s "$2" | cmp -s - "$1"; else [ -z "$2" ]; fi
}
if ! same "$greeter" "$greeter_old" || ! same "$seat" "$seat_old"; then
    echo "Something else changed these settings just now. Nothing was saved." >&2
    exit 3
fi
first= second=
trap 'rm -f -- "$first" "$second"' EXIT
while [ $# -ge 2 ]; do
    case $2 in ''|.*|*/*) exit 4 ;; esac
    mkdir -p -- "$root/usr/local/share/backgrounds"
    install -m 644 -- "$1" "$root/usr/local/share/backgrounds/$2"
    shift 2
done
mkdir -p -- "$folder"
stage() {
    target=$(readlink -f -- "$1")
    draft=$(mktemp "$target.XXXXXX")
    printf %s "$2" >"$draft"
    chmod 644 "$draft"
}
if [ "$greeter_write" = w ]; then
    stage "$greeter" "$greeter_new"
    first=$draft greeter=$target
fi
if [ "$seat_write" = w ]; then
    stage "$seat" "$seat_new"
    second=$draft seat=$target
fi
if [ -n "$first" ]; then mv -f -- "$first" "$greeter"; fi
if [ -n "$second" ]; then mv -f -- "$second" "$seat"; fi
"#;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub name: String,
    pub full_name: String,
    /// An encrypted home folder cannot be opened without the password.
    pub encrypted: bool,
}

/// The text of the files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Files {
    pub greeter: String,
    pub seat: String,
    /// The other files LightDM reads, before `lightdm.conf`.
    pub below: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub values: Values,
    pub files: Files,
    pub accounts: Vec<Account>,
    pub themes: Vec<String>,
    pub icons: Vec<String>,
    pub pointers: Vec<String>,
    pub monitors: Vec<String>,
    /// Layouts of the on-screen keyboard: the file and its name.
    pub keyboards: Vec<(String, String)>,
    pub guests: bool,
    pub numlock: bool,
}

/// `None` when another program signs people in.
pub type Screen = Option<Box<Status>>;

/// The system's folder. A debug build can be pointed at a made-up one, for tests.
pub fn root() -> PathBuf {
    if cfg!(debug_assertions)
        && let Some(root) = std::env::var_os("SHELLWIZ_GREETER_ROOT")
    {
        return root.into();
    }
    "/".into()
}

fn under(root: &Path, path: &str) -> PathBuf {
    root.join(path.trim_start_matches('/'))
}

// The files.

fn header(line: &str) -> Option<&str> {
    line.trim_end().strip_prefix('[')?.strip_suffix(']')
}

fn entry(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    if line.starts_with('#') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    Some((key.trim_end(), value.trim_start().trim_end_matches('\r')))
}

/// Whether the program that reads the file accepts every line of it.
fn readable(text: &str) -> bool {
    let mut inside = false;
    text.lines().all(|line| {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            true
        } else if header(line).is_some() {
            inside = true;
            true
        } else {
            inside && line.contains('=')
        }
    })
}

/// Every `section, key, value`, in the order of the file.
fn entries(text: &str) -> impl Iterator<Item = (&str, &str, &str)> {
    let mut section = "";
    text.lines().filter_map(move |line| {
        if let Some(name) = header(line) {
            section = name;
            return None;
        }
        entry(line).map(|(key, value)| (section, key, value))
    })
}

fn get<'a>(text: &'a str, section: &str, key: &str) -> Option<&'a str> {
    entries(text)
        .filter(|(at, name, _)| *at == section && *name == key)
        .last()
        .map(|(_, _, value)| value)
}

/// Changes one key and leaves every other line alone. `None` removes it.
fn set(text: &str, section: &str, key: &str, value: Option<&str>) -> String {
    let mut lines: Vec<String> = text.split_inclusive('\n').map(str::to_owned).collect();
    let mut at = "";
    let mut found = Vec::new();
    // Where a new line of the section goes.
    let mut end = None;
    for (index, line) in text.split_inclusive('\n').enumerate() {
        let line = line.trim_end_matches(['\n', '\r']);
        if let Some(name) = header(line) {
            at = name;
        } else if at == section && entry(line).is_some_and(|(name, _)| name == key) {
            found.push(index);
        }
        if at == section && !line.trim().is_empty() && !line.trim_start().starts_with('#') {
            end = Some(index);
        }
    }
    match (value, found.last()) {
        (None, _) => {
            for index in found.into_iter().rev() {
                lines.remove(index);
            }
        }
        // The last line of a key is the one that counts.
        (Some(value), Some(&index)) => lines[index] = format!("{key}={value}\n"),
        (Some(value), None) => {
            if let Some(last) = lines.last_mut().filter(|last| !last.ends_with('\n')) {
                last.push('\n');
            }
            match end {
                Some(index) => lines.insert(index + 1, format!("{key}={value}\n")),
                None => {
                    if lines.last().is_some_and(|line| !line.trim().is_empty()) {
                        lines.push("\n".into());
                    }
                    lines.push(format!("[{section}]\n{key}={value}\n"));
                }
            }
        }
    }
    lines.concat()
}

fn escape(value: &str) -> String {
    let value = value.replace('\\', "\\\\");
    match value.strip_prefix(' ') {
        Some(rest) => format!("\\s{rest}"),
        None => value,
    }
}

fn unescape(value: &str) -> String {
    let mut out = String::new();
    let mut letters = value.chars();
    while let Some(letter) = letters.next() {
        if letter != '\\' {
            out.push(letter);
            continue;
        }
        match letters.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// Whether a section of `lightdm.conf` applies to the first seat.
fn first_seat(section: &str) -> bool {
    section == "SeatDefaults"
        || section.strip_prefix("Seat:").is_some_and(|pattern| {
            pattern == "seat0"
                || pattern
                    .strip_suffix('*')
                    .is_some_and(|start| "seat0".starts_with(start))
        })
}

fn for_all_seats(section: &str) -> bool {
    matches!(section, "SeatDefaults" | "Seat:*")
}

/// What LightDM would use: later files win, and a section for this seat wins
/// over the one for all seats.
fn seat_value<'a>(texts: impl Iterator<Item = &'a str> + Clone, key: &str) -> Option<&'a str> {
    let last = |special: bool| {
        texts
            .clone()
            .flat_map(entries)
            .filter(|(section, name, _)| {
                *name == key && first_seat(section) && for_all_seats(section) != special
            })
            .last()
            .map(|(_, _, value)| value)
    };
    last(true).or_else(|| last(false))
}

fn layers(files: &Files) -> impl Iterator<Item = &str> + Clone {
    files.below.iter().chain([&files.seat]).map(String::as_str)
}

fn values(files: &Files, defaults: &Values) -> Values {
    let mut values = Values::new();
    for (key, fallback) in GREETER {
        let value = match get(&files.greeter, "Greeter", key) {
            Some(value) => unescape(value),
            None => defaults
                .get(key)
                .cloned()
                .unwrap_or_else(|| fallback.into()),
        };
        values.insert(key, value);
    }
    for (key, fallback) in SEAT {
        let value = seat_value(layers(files), key).map_or_else(|| fallback.into(), unescape);
        values.insert(key, value);
    }
    // Yes and no can also be written as numbers.
    for (key, fallback) in SEAT.iter().chain(&GREETER) {
        let yes_or_no = matches!(*fallback, "true" | "false");
        if yes_or_no && let Some(value) = values.get_mut(key) {
            *value = matches!(value.trim(), "true" | "1").to_string();
        }
    }
    values
}

/// The files with these changes.
fn plan(files: &Files, changes: &Values) -> Files {
    let mut new = files.clone();
    for (key, value) in changes {
        let escaped = escape(value);
        let Some((_, nothing)) = SEAT.iter().find(|(name, _)| name == key) else {
            new.greeter = set(&new.greeter, "Greeter", key, Some(&escaped));
            continue;
        };
        // Nothing needs no line, unless another file says something else.
        let from_below = files
            .below
            .iter()
            .any(|text| entries(text).any(|(at, name, _)| name == *key && first_seat(at)));
        let remove = !from_below
            && matches!(*key, "autologin-user" | "autologin-user-timeout")
            && value == nothing;
        let mut sections = vec!["Seat:*".to_owned()];
        for (section, name, _) in layers(files).flat_map(entries) {
            // A section for this seat would win over the one for all seats.
            let special = first_seat(section) && !for_all_seats(section);
            let old_style = section == "SeatDefaults" && get(&files.seat, section, key).is_some();
            if name == *key && (special || old_style) && !sections.iter().any(|s| s == section) {
                sections.push(section.to_owned());
            }
        }
        for section in sections {
            new.seat = set(
                &new.seat,
                &section,
                key,
                (!remove).then_some(escaped.as_str()),
            );
        }
    }
    new
}

// Reading.

fn text(path: &Path) -> Result<String, String> {
    let trouble = || "The settings of the sign-in screen could not be read.".to_owned();
    match fs::read_to_string(path) {
        Ok(text) if text.len() <= LARGEST_FILE && readable(&text) => Ok(text),
        Ok(_) => {
            Err("A settings file of the sign-in screen is damaged, so it was left as it is.".into())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(_) => Err(trouble()),
    }
}

fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort_by_key(|name| name.to_lowercase());
    names
}

fn files(root: &Path) -> Result<Files, String> {
    let mut below = Vec::new();
    for folder in [
        "usr/share/lightdm/lightdm.conf.d",
        "usr/local/share/lightdm/lightdm.conf.d",
        "etc/xdg/lightdm/lightdm.conf.d",
        "etc/lightdm/lightdm.conf.d",
    ] {
        let folder = root.join(folder);
        let mut names = names_in(&folder);
        names.sort();
        below.extend(
            names
                .iter()
                .filter(|name| name.ends_with(".conf"))
                .filter_map(|name| fs::read_to_string(folder.join(name)).ok()),
        );
    }
    Ok(Files {
        greeter: text(&root.join("etc/lightdm/slick-greeter.conf"))?,
        seat: text(&root.join("etc/lightdm/lightdm.conf"))?,
        below,
    })
}

/// Whether LightDM with the Slick greeter is what asks who signs in.
fn in_use(root: &Path, files: &Files) -> bool {
    let installed = root.join("usr/sbin/lightdm").exists()
        && (root.join("usr/sbin/slick-greeter").exists()
            || root
                .join("usr/share/xgreeters/slick-greeter.desktop")
                .exists());
    // The service that starts is what counts. Older systems only name it.
    let service = fs::read_link(root.join("etc/systemd/system/display-manager.service"))
        .ok()
        .and_then(|target| Some(target.file_name()?.to_string_lossy() == "lightdm.service"));
    let active = service.unwrap_or_else(|| {
        fs::read_to_string(root.join("etc/X11/default-display-manager"))
            .is_ok_and(|path| path.trim().ends_with("/lightdm"))
    });
    let greeter = seat_value(layers(files), "greeter-session");
    installed && active && greeter.is_none_or(|name| name.trim() == "slick-greeter")
}

/// The people in a `passwd` file, without the accounts of services.
fn accounts(passwd: &str, encrypted: &[String]) -> Vec<Account> {
    passwd
        .lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split(':').collect();
            let [name, _, id, _, about, _, shell] = fields[..] else {
                return None;
            };
            let id: u32 = id.parse().ok()?;
            let person = (1000..60_000).contains(&id)
                && !shell.ends_with("/nologin")
                && !shell.ends_with("/false");
            person.then(|| Account {
                name: name.into(),
                full_name: about.split(',').next().unwrap_or_default().into(),
                encrypted: encrypted.iter().any(|each| each == name),
            })
        })
        .collect()
}

fn themes(root: &Path, fits: impl Fn(&Path) -> bool) -> Vec<String> {
    names_in(root)
        .into_iter()
        .filter(|name| fits(&root.join(name)))
        .collect()
}

fn app_theme(folder: &Path) -> bool {
    folder.join("gtk-2.0").exists()
        && names_in(folder)
            .iter()
            .any(|name| name.starts_with("gtk-3."))
}

fn icon_theme(folder: &Path) -> bool {
    fs::read_to_string(folder.join("index.theme"))
        .is_ok_and(|text| text.lines().any(|line| line.starts_with("Directories=")))
}

fn pointer_theme(folder: &Path) -> bool {
    folder.join("cursors").is_dir() || folder.join("cursor.theme").exists()
}

/// `Full_Keyboard.onboard` becomes `Full Keyboard`.
fn layout_name(file: &str) -> Option<String> {
    Some(file.strip_suffix(".onboard")?.replace('_', " "))
}

/// The names of the connected displays, from `xrandr --query`.
fn connected(printed: &str) -> Vec<String> {
    printed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let name = words.next()?;
            (words.next()? == "connected").then(|| name.to_owned())
        })
        .collect()
}

/// The defaults of the installed greeter, without what this person has set.
fn defaults() -> Values {
    let printed = control::run(
        "env",
        &[
            "GSETTINGS_BACKEND=memory",
            "gsettings",
            "list-recursively",
            "x.dm.slick-greeter",
        ],
        Duration::from_secs(5),
    )
    .unwrap_or_default();
    parse_defaults(&printed)
}

fn parse_defaults(printed: &str) -> Values {
    printed
        .lines()
        .filter_map(|line| {
            let (_, rest) = line.split_once(' ')?;
            let (key, value) = rest.split_once(' ')?;
            let (key, _) = GREETER.iter().find(|(name, _)| *name == key)?;
            let value = control::unquote(value).unwrap_or_else(|| value.to_owned());
            Some((*key, value))
        })
        .collect()
}

pub fn read(root: &Path) -> Result<Screen, String> {
    let files = files(root)?;
    if !in_use(root, &files) {
        return Ok(None);
    }
    let passwd = fs::read_to_string(root.join("etc/passwd")).unwrap_or_default();
    let icons = root.join("usr/share/icons");
    let monitors = control::run("xrandr", &["--query"], Duration::from_secs(5));
    Ok(Some(Box::new(Status {
        values: values(&files, &defaults()),
        accounts: accounts(&passwd, &names_in(&root.join("home/.ecryptfs"))),
        themes: themes(&root.join("usr/share/themes"), app_theme),
        icons: themes(&icons, icon_theme),
        pointers: themes(&icons, pointer_theme),
        monitors: connected(&monitors.unwrap_or_default()),
        keyboards: names_in(&under(root, LAYOUTS))
            .iter()
            .filter_map(|file| Some((format!("{LAYOUTS}/{file}"), layout_name(file)?)))
            .collect(),
        guests: root.join("usr/sbin/guest-account").exists(),
        numlock: root.join("usr/bin/numlockx").exists(),
        files,
    })))
}

// Saving.

/// Refuses anything that could leave the sign-in screen broken.
fn check(status: &Status, changes: &Values) -> Result<(), String> {
    for (key, value) in changes {
        let number = |low, high| {
            value
                .parse::<u32>()
                .is_ok_and(|n| (low..=high).contains(&n))
        };
        let listed = |list: &[String]| list.iter().any(|each| each == value);
        let good = !value.chars().any(char::is_control)
            && match *key {
                "autologin-user" => {
                    value.is_empty() || status.accounts.iter().any(|a| a.name == *value)
                }
                "autologin-user-timeout" => number(0, LONGEST_DELAY),
                "cursor-theme-size" => number(POINTER_SIZES.0, POINTER_SIZES.1),
                "background-color" => color(value).is_some(),
                "theme-name" => listed(&status.themes),
                "icon-theme-name" => listed(&status.icons),
                "cursor-theme-name" => listed(&status.pointers),
                "content-align" => matches!(value.as_str(), "left" | "center" | "right"),
                "enable-hidpi" => matches!(value.as_str(), "auto" | "on" | "off"),
                "only-on-monitor" => value == "auto" || listed(&status.monitors),
                "onscreen-keyboard-layout" => status.keyboards.iter().any(|(f, _)| f == value),
                "clock-format" => !value.is_empty() && value.len() <= 64,
                key if PICTURE_KEYS.contains(&key) => value.is_empty() || value.starts_with('/'),
                _ => matches!(value.as_str(), "true" | "false"),
            };
        if !good {
            return Err("One of the choices is no longer possible. Nothing was saved.".into());
        }
    }
    Ok(())
}

/// `#1e90ff` as its three parts.
pub fn color(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let part = |at| u8::from_str_radix(&hex[at..at + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// Whether the sign-in screen, which runs as another user, can open the file.
fn open_to_all(path: &Path) -> bool {
    let mode = |path: &Path| fs::metadata(path).map_or(0, |data| data.permissions().mode());
    mode(path) & 0o004 != 0
        && path
            .ancestors()
            .skip(1)
            .filter(|folder| !folder.as_os_str().is_empty())
            .all(|folder| mode(folder) & 0o001 != 0)
}

/// The name to show for a stored picture. A copy made here has a mark at its
/// end, which means nothing to a person.
pub fn shown_name(path: &str) -> String {
    let path = Path::new(path);
    let part =
        |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, extension) = (part(path.file_stem()), part(path.extension()));
    match stem.rsplit_once('-') {
        Some((name, mark))
            if path.starts_with(COPIES)
                && mark.len() == 8
                && mark.bytes().all(|b| b.is_ascii_hexdigit()) =>
        {
            format!("{name}.{extension}")
        }
        _ => part(path.file_name()),
    }
}

/// The path to store for a picture, and the copy that has to be made.
fn picture(path: &Path) -> Result<(String, Option<(String, String)>), String> {
    let unusable = || "That file cannot be used as a picture. Nothing was saved.".to_owned();
    let real = fs::canonicalize(path).map_err(|_| unusable())?;
    let data = fs::metadata(&real).map_err(|_| unusable())?;
    if !data.is_file() || data.len() > LARGEST_PICTURE {
        return Err(unusable());
    }
    let bytes = fs::read(&real).map_err(|_| unusable())?;
    let kind = match image::guess_format(&bytes) {
        Ok(image::ImageFormat::Png) => "png",
        Ok(image::ImageFormat::Jpeg) => "jpg",
        _ => return Err(unusable()),
    };
    let written = |path: &Path| path.to_str().map(str::to_owned).ok_or_else(unusable);
    if open_to_all(&real) {
        // A link in a public folder keeps following the system's updates.
        let stored = if open_to_all(path) { path } else { &real };
        return Ok((written(stored)?, None));
    }
    let stem: String = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' {
                c
            } else {
                '-'
            }
        })
        .take(40)
        .collect();
    // Another picture of the same name keeps its own copy.
    let mut mark = DefaultHasher::new();
    bytes.hash(&mut mark);
    let name = format!("{stem}-{:08x}.{kind}", mark.finish() as u32);
    Ok((format!("{COPIES}/{name}"), Some((written(&real)?, name))))
}

/// Stores the changes. `run` gets the arguments for `/bin/sh`.
fn save_with(
    root: &Path,
    status: &Status,
    changes: &Values,
    run: impl FnOnce(&[&str]) -> Result<String, String>,
) -> Result<(), String> {
    let mut changes = changes.clone();
    changes.retain(|key, value| status.values.get(key) != Some(value));
    // Without the list there must be a field for the name.
    let after = |key: &str| changes.get(key).or_else(|| status.values.get(key));
    if after("greeter-hide-users").is_some_and(|hide| hide == "true")
        && after("greeter-show-manual-login").is_some_and(|typed| typed != "true")
    {
        changes.insert("greeter-show-manual-login", "true".into());
    }
    check(status, &changes)?;
    let mut copies = Vec::new();
    for key in PICTURE_KEYS {
        if let Some(value) = changes.get_mut(key).filter(|value| !value.is_empty()) {
            let (stored, copy) = picture(Path::new(value.as_str()))?;
            *value = stored;
            copies.extend(copy);
        }
    }
    let old = &status.files;
    let new = plan(old, &changes);
    let write = |changed| if changed { "w" } else { "-" };
    if new == *old {
        return Ok(());
    }
    let base = root.to_string_lossy();
    let mut arguments = vec![
        "-c",
        SCRIPT,
        "sign-in-screen",
        base.trim_end_matches('/'),
        write(new.greeter != old.greeter),
        &old.greeter,
        &new.greeter,
        write(new.seat != old.seat),
        &old.seat,
        &new.seat,
    ];
    for (from, name) in &copies {
        arguments.extend([from.as_str(), name.as_str()]);
    }
    run(&arguments)?;
    let now = files(root)?;
    if now.greeter != new.greeter || now.seat != new.seat {
        return Err("The settings were not stored as chosen. Look them over once more.".into());
    }
    Ok(())
}

pub fn save(root: &Path, changes: &Values) -> Result<(), String> {
    let status = read(root)?.ok_or("Another program shows the sign-in screen now.")?;
    save_with(root, &status, changes, |arguments| {
        control::run_as_admin("/bin/sh", arguments)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changes(pairs: &[(&'static str, &str)]) -> Values {
        pairs.iter().map(|(k, v)| (*k, (*v).to_owned())).collect()
    }

    #[test]
    fn a_missing_file_gets_its_section() {
        assert_eq!(
            set("", "Greeter", "draw-grid", Some("false")),
            "[Greeter]\ndraw-grid=false\n"
        );
        assert_eq!(set("", "Greeter", "draw-grid", None), "");
    }

    #[test]
    fn comments_unknown_keys_and_other_sections_stay() {
        let text = "# top\n[Greeter]\n#draw-grid=true\n mystery = 1\n\n# about other\n[Other]\ndraw-grid=true";
        let new = set(text, "Greeter", "draw-grid", Some("false"));
        assert_eq!(
            new,
            "# top\n[Greeter]\n#draw-grid=true\n mystery = 1\ndraw-grid=false\n\n# about other\n[Other]\ndraw-grid=true\n"
        );
        assert_eq!(get(&new, "Greeter", "draw-grid"), Some("false"));
        assert_eq!(get(&new, "Greeter", "mystery"), Some("1"));
        assert_eq!(set(&new, "Greeter", "draw-grid", None), format!("{text}\n"));
    }

    #[test]
    fn the_last_of_a_repeated_key_counts_and_all_of_them_go() {
        let text = "[Greeter]\nlogo=a\n[X]\nlogo=x\n[Greeter]\nlogo = b\n";
        assert_eq!(get(text, "Greeter", "logo"), Some("b"));
        assert_eq!(
            set(text, "Greeter", "logo", Some("c")),
            "[Greeter]\nlogo=a\n[X]\nlogo=x\n[Greeter]\nlogo=c\n"
        );
        assert_eq!(
            set(text, "Greeter", "logo", None),
            "[Greeter]\n[X]\nlogo=x\n[Greeter]\n"
        );
    }

    #[test]
    fn damaged_files_are_recognized() {
        assert!(readable("# a\n\n[Seat:*]\na=b\n"));
        assert!(!readable("a=b\n"));
        assert!(!readable("[Seat:*]\nnonsense\n"));
    }

    #[test]
    fn values_are_escaped_as_the_files_want() {
        for value in ["", " lead", "a\\b", "%H:%M"] {
            assert_eq!(unescape(&escape(value)), value);
        }
        assert_eq!(escape(" a"), "\\sa");
    }

    #[test]
    fn later_files_and_the_own_seat_win() {
        let files = Files {
            below: vec!["[Seat:*]\nallow-guest=false\nautologin-user=ann\n".into()],
            seat: "[SeatDefaults]\nautologin-user=bo\n[Seat:seat0]\nautologin-user-timeout=7\n[Seat:*]\nautologin-user-timeout=3\n[Seat:other]\nautologin-user=no\n"
                .into(),
            greeter: "[Greeter]\ndraw-grid=1\n".into(),
        };
        let values = values(&files, &changes(&[("theme-name", "Sea")]));
        assert_eq!(values["allow-guest"], "false");
        assert_eq!(values["autologin-user"], "bo");
        assert_eq!(values["autologin-user-timeout"], "7");
        assert_eq!(values["draw-grid"], "true");
        assert_eq!(values["theme-name"], "Sea");
        assert_eq!(values["content-align"], "left");

        let new = plan(&files, &changes(&[("autologin-user-timeout", "9")]));
        assert_eq!(
            seat_value(layers(&new), "autologin-user-timeout"),
            Some("9")
        );
        assert!(new.seat.contains("[Seat:other]\nautologin-user=no\n"));
        let new = plan(&files, &changes(&[("autologin-user", "cy")]));
        assert_eq!(seat_value(layers(&new), "autologin-user"), Some("cy"));
        assert_eq!(new.greeter, files.greeter);
    }

    #[test]
    fn nobody_removes_the_line_unless_another_file_names_someone() {
        let none = changes(&[("autologin-user", "")]);
        let mut files = Files {
            seat: "[Seat:*]\n# keep\nautologin-user=ann\n".into(),
            ..Files::default()
        };
        assert_eq!(plan(&files, &none).seat, "[Seat:*]\n# keep\n");
        files.below = vec!["[Seat:*]\nautologin-user=bo\n".into()];
        let new = plan(&files, &none);
        assert_eq!(new.seat, "[Seat:*]\n# keep\nautologin-user=\n");
        assert_eq!(seat_value(layers(&new), "autologin-user"), Some(""));
    }

    fn status() -> Status {
        Status {
            values: values(&Files::default(), &Values::new()),
            accounts: vec![Account {
                name: "ann".into(),
                ..Account::default()
            }],
            themes: vec!["Sea".into()],
            monitors: vec!["DP-1".into()],
            ..Status::default()
        }
    }

    #[test]
    fn only_sound_values_are_written() {
        let status = status();
        for good in [
            ("autologin-user", "ann"),
            ("autologin-user", ""),
            ("autologin-user-timeout", "600"),
            ("cursor-theme-size", "5"),
            ("background-color", "#00fF10"),
            ("theme-name", "Sea"),
            ("only-on-monitor", "DP-1"),
            ("draw-grid", "false"),
        ] {
            assert!(check(&status, &changes(&[good])).is_ok(), "{good:?}");
        }
        for bad in [
            ("autologin-user", "eve"),
            ("autologin-user-timeout", "601"),
            ("cursor-theme-size", "51"),
            ("background-color", "red"),
            ("theme-name", "Gone"),
            ("clock-format", "%H\n[Seat:*]"),
            ("background", "relative.png"),
            ("draw-grid", "yes"),
        ] {
            assert!(check(&status, &changes(&[bad])).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn people_are_told_apart_from_services() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\nann:x:1000:1000:Ann Lee,,,:/home/ann:/bin/bash\nsvc:x:1001:1001::/x:/usr/sbin/nologin\nnobody:x:65534:65534::/:/bin/sh\nbroken\n";
        assert_eq!(
            accounts(passwd, &["ann".into()]),
            [Account {
                name: "ann".into(),
                full_name: "Ann Lee".into(),
                encrypted: true,
            }]
        );
    }

    #[test]
    fn displays_and_defaults_are_read_from_tools() {
        assert_eq!(
            connected("Screen 0: x\neDP-1 connected primary 1x1\n  1x1 60\nHDMI-1 disconnected\n"),
            ["eDP-1"]
        );
        let found = parse_defaults(
            "x.dm.slick-greeter clock-format '%a, %H:%M'\nx.dm.slick-greeter cursor-theme-size 24\n",
        );
        assert_eq!(found["clock-format"], "%a, %H:%M");
        assert_eq!(found["cursor-theme-size"], "24");
        assert_eq!(layout_name("Full_Keys.onboard"), Some("Full Keys".into()));
        assert_eq!(layout_name("a.svg"), None);
    }

    struct Folder(PathBuf);
    impl Folder {
        /// A made-up system that signs people in the usual way.
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("greeter-{name}-{}", std::process::id()));
            for folder in ["usr/sbin", "etc/lightdm", "etc/X11"] {
                fs::create_dir_all(root.join(folder)).unwrap();
            }
            for file in ["usr/sbin/lightdm", "usr/sbin/slick-greeter"] {
                fs::write(root.join(file), "").unwrap();
            }
            fs::write(
                root.join("etc/X11/default-display-manager"),
                "/usr/sbin/lightdm\n",
            )
            .unwrap();
            Self(root)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn shell(arguments: &[&str]) -> Result<String, String> {
        control::run("/bin/sh", arguments, Duration::from_secs(10))
    }

    fn status_of(root: &Path) -> Status {
        let files = files(root).unwrap();
        Status {
            values: values(&files, &Values::new()),
            files,
            ..status()
        }
    }

    #[test]
    fn another_sign_in_program_is_noticed() {
        let system = Folder::new("other");
        let root = &system.0;
        assert!(in_use(root, &files(root).unwrap()));
        let other = Files {
            seat: "[Seat:*]\ngreeter-session=other-greeter\n".into(),
            ..Files::default()
        };
        assert!(!in_use(root, &other));
        fs::create_dir_all(root.join("etc/systemd/system")).unwrap();
        std::os::unix::fs::symlink(
            "/lib/systemd/system/gdm.service",
            root.join("etc/systemd/system/display-manager.service"),
        )
        .unwrap();
        assert!(!in_use(root, &Files::default()));
    }

    #[test]
    fn saving_writes_only_what_changed_and_keeps_the_rest() {
        let system = Folder::new("save");
        let root = &system.0;
        let greeter = root.join("etc/lightdm/slick-greeter.conf");
        let seat = root.join("etc/lightdm/lightdm.conf");

        // Nothing differs, so nothing runs and no file appears.
        let same = changes(&[("draw-grid", "true")]);
        save_with(root, &status_of(root), &same, |_| panic!("no run")).unwrap();
        assert!(!greeter.exists() && !seat.exists());

        let hide = changes(&[("greeter-hide-users", "true"), ("autologin-user", "ann")]);
        save_with(root, &status_of(root), &hide, shell).unwrap();
        assert!(!greeter.exists());
        let text = fs::read_to_string(&seat).unwrap();
        assert!(text.contains("greeter-show-manual-login=true\n"), "{text}");
        assert!(text.contains("autologin-user=ann\n"), "{text}");
        assert_eq!(
            fs::metadata(&seat).unwrap().permissions().mode() & 0o777,
            0o644
        );

        fs::write(&greeter, "# mine\n[Greeter]\nstrange='$(x)'\n\n\n").unwrap();
        let grid = changes(&[("draw-grid", "false")]);
        save_with(root, &status_of(root), &grid, shell).unwrap();
        assert_eq!(
            fs::read_to_string(&greeter).unwrap(),
            "# mine\n[Greeter]\nstrange='$(x)'\ndraw-grid=false\n\n\n"
        );
        // No drafts are left behind.
        assert_eq!(names_in(&root.join("etc/lightdm")).len(), 2);
    }

    #[test]
    fn a_file_changed_meanwhile_is_not_overwritten() {
        let system = Folder::new("meanwhile");
        let root = &system.0;
        let greeter = root.join("etc/lightdm/slick-greeter.conf");
        let before = status_of(root);
        fs::write(&greeter, "[Greeter]\nlogo=/x\n").unwrap();
        let result = save_with(root, &before, &changes(&[("draw-grid", "false")]), shell);
        assert!(result.unwrap_err().starts_with("Something else"));
        assert_eq!(
            fs::read_to_string(&greeter).unwrap(),
            "[Greeter]\nlogo=/x\n"
        );
    }

    #[test]
    fn a_private_picture_is_copied_and_others_are_refused() {
        let system = Folder::new("picture");
        let root = &system.0;
        let private = root.join("private");
        fs::create_dir_all(&private).unwrap();
        fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
        let photo = private.join("my photo.png");
        fs::write(&photo, b"\x89PNG\r\n\x1a\n made up").unwrap();
        let choose = changes(&[("background", photo.to_str().unwrap())]);
        save_with(root, &status_of(root), &choose, shell).unwrap();
        let stored = get(&status_of(root).files.greeter, "Greeter", "background")
            .unwrap()
            .to_owned();
        assert!(
            stored.starts_with("/usr/local/share/backgrounds/my photo-"),
            "{stored}"
        );
        let copy = under(root, &stored);
        assert_eq!(fs::read(&copy).unwrap(), fs::read(&photo).unwrap());
        assert_eq!(
            fs::metadata(&copy).unwrap().permissions().mode() & 0o777,
            0o644
        );

        let text = private.join("notes.jpg");
        fs::write(&text, "not a picture").unwrap();
        let choose = changes(&[("logo", text.to_str().unwrap())]);
        assert!(save_with(root, &status_of(root), &choose, |_| panic!("no run")).is_err());
    }

    #[test]
    fn a_copy_is_shown_under_its_own_name() {
        let copy = format!("{COPIES}/our summer-0a1b2c3d.jpg");
        assert_eq!(shown_name(&copy), "our summer.jpg");
        assert_eq!(
            shown_name("/a/our-summer-0a1b2c3d.jpg"),
            "our-summer-0a1b2c3d.jpg"
        );
        assert_eq!(shown_name(""), "");
    }

    #[test]
    fn a_public_picture_stays_where_it_is() {
        assert!(open_to_all(Path::new("/usr/bin/env")));
        assert!(!open_to_all(Path::new("/nonexistent")));
    }
}
