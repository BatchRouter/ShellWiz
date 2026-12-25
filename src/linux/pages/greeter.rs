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

#[path = "greeter/keyfile.rs"]
mod keyfile;
use keyfile::*;

pub const PICTURES: &[&str] = &["*.jpg", "*.jpeg", "*.png"];
pub const LONGEST_DELAY: u32 = 600;
pub const POINTER_SIZES: (u32, u32) = (5, 50);
const LARGEST_FILE: usize = 60_000;
const LARGEST_PICTURE: u64 = 50_000_000;
const LAYOUTS: &str = "/usr/share/onboard/layouts";
const COPIES: &str = "/usr/local/share/backgrounds";
/// Time for the person to type an administrator password.
const ADMIN_LIMIT: Duration = Duration::from_secs(600);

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
/// then for each picture its size and the name of its copy. The pictures
/// themselves arrive as input: a path could lead somewhere else by now.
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
first= second= copy=
trap 'rm -f -- "$first" "$second" "$copy"' EXIT
pictures=$root/usr/local/share/backgrounds
while [ $# -ge 2 ]; do
    case $2 in ''|.*|*/*) exit 4 ;; esac
    mkdir -p -- "$pictures"
    copy=$(mktemp "$pictures/.copy.XXXXXX")
    dd bs=1M count="$1" iflag=fullblock,count_bytes status=none >"$copy"
    if [ "$(wc -c <"$copy")" -ne "$1" ]; then
        echo "The picture did not arrive whole. Nothing was saved." >&2
        exit 5
    fi
    chmod 644 "$copy"
    mv -f -- "$copy" "$pictures/$2"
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

/// What a picture held when it was checked, and the name of its copy.
type Checked = (Vec<u8>, String);

/// The path to store for a picture, and the copy that has to be made.
fn picture(path: &Path) -> Result<(String, Option<Checked>), String> {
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
    Ok((format!("{COPIES}/{name}"), Some((bytes, name))))
}

/// Stores the changes. `run` gets the arguments and the input for `/bin/sh`.
fn save_with(
    root: &Path,
    status: &Status,
    changes: &Values,
    run: impl FnOnce(&[&str], &[u8]) -> Result<String, String>,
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
    let sizes: Vec<_> = copies.iter().map(|(b, _)| b.len().to_string()).collect();
    for (size, (_, name)) in sizes.iter().zip(&copies) {
        arguments.extend([size.as_str(), name.as_str()]);
    }
    let pictures: Vec<_> = copies
        .iter()
        .flat_map(|(bytes, _)| bytes)
        .copied()
        .collect();
    run(&arguments, &pictures)?;
    let now = files(root)?;
    if now.greeter != new.greeter || now.seat != new.seat {
        return Err("The settings were not stored as chosen. Look them over once more.".into());
    }
    Ok(())
}

pub fn save(root: &Path, changes: &Values) -> Result<(), String> {
    let status = read(root)?.ok_or("Another program shows the sign-in screen now.")?;
    save_with(root, &status, changes, |arguments, pictures| {
        let arguments: Vec<_> = ["/bin/sh"].iter().chain(arguments).copied().collect();
        control::run_with("pkexec", &arguments, Some(pictures), ADMIN_LIMIT)
    })
}

#[cfg(test)]
#[path = "greeter/tests.rs"]
mod tests;
