//! What GRUB shows and starts when the computer is turned on.
//!
//! A broken file here can keep the computer from starting. Changes go into a
//! new list beside the old one, which `save.sh` looks over before it counts.
use crate::control;
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

#[path = "boot/menu.rs"]
mod menu;
use menu::set;
pub use menu::{Entry, Kind};

const SCRIPT: &str = include_str!("boot/save.sh");
/// Looking for other systems on all drives takes a while.
const ADMIN_LIMIT: Duration = Duration::from_secs(900);
const LIMIT: Duration = Duration::from_secs(5);

/// Prints the values that count. `$1` is the root.
const READ: &str = r#"
. "$1/etc/default/grub" >/dev/null 2>&1
for each in "$1"/etc/default/grub.d/*.cfg; do
    if [ -e "$each" ]; then . "$each" >/dev/null 2>&1; fi
done
printf '%s\n' "style=$GRUB_TIMEOUT_STYLE" "wait=$GRUB_TIMEOUT" "start=$GRUB_DEFAULT" \
    "keep=$GRUB_SAVEDEFAULT" "files=$GRUB_ENABLE_BLSCFG"
"#;

/// Prints the lines that name the entries. Nothing else is read, because the
/// file may hold a password.
const LIST: &str = r#"
for each in "$1/boot/grub" "$1/boot/grub2"; do
    if [ -f "$each/grub.cfg" ]; then
        exec grep -E '^[[:space:]]*(menuentry |submenu |\}[[:space:]]*$)' "$each/grub.cfg"
    fi
done
"#;

/// Notes the entry for the next start, or forgets it when `$2` is empty.
const NEXT: &str = r#"
set -eu
tool=$(command -v grub-editenv || command -v grub2-editenv)
for each in "$1/boot/grub" "$1/boot/grub2"; do
    if [ -f "$each/grub.cfg" ]; then
        if [ -z "$2" ]; then exec "$tool" "$each/grubenv" unset next_entry; fi
        grep -qF -- "'${2##*>}'" "$each/grub.cfg" || {
            echo "That system is no longer in the list." >&2
            exit 3
        }
        exec "$tool" "$each/grubenv" set "next_entry=$2"
    fi
done
"#;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    First,
    /// The one that was chosen last time.
    Last,
    /// An id, or a place in the list that somebody wrote down.
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub start: Start,
    pub shown: bool,
    /// Seconds. `None` waits until something is chosen.
    pub wait: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub choice: Choice,
    /// GRUB can write down what was chosen.
    pub remembers: bool,
    /// The systems are kept in files of their own, which choose the first one.
    pub own_files: bool,
    /// The entry for the next start only.
    pub next: Option<String>,
    text: String,
    /// The style, time, first system and memory as they are written down.
    values: [String; 4],
}

/// What came of saving.
#[derive(Debug, PartialEq, Eq)]
pub enum Saved {
    Done,
    /// Nothing was saved, because these would no longer be in the list.
    Lost(Vec<String>),
}

/// The system's folder. A debug build can be pointed at a made-up one, for tests.
pub fn root() -> PathBuf {
    if cfg!(debug_assertions)
        && let Some(root) = std::env::var_os("SHELLWIZ_BOOT_ROOT")
    {
        return root.into();
    }
    "/".into()
}

/// The root as the scripts want it.
fn base(root: &Path) -> String {
    root.to_string_lossy().trim_end_matches('/').to_owned()
}

fn folder(root: &Path) -> Option<PathBuf> {
    let folders = ["boot/grub", "boot/grub2"].map(|folder| root.join(folder));
    folders
        .into_iter()
        .find(|folder| folder.join("grub.cfg").exists())
}

fn tool(root: &Path) -> bool {
    ["usr/sbin/grub-mkconfig", "usr/sbin/grub2-mkconfig"]
        .iter()
        .chain(&["usr/bin/grub-mkconfig", "usr/bin/grub2-mkconfig"])
        .any(|tool| root.join(tool).exists())
}

pub fn present() -> bool {
    let root = root();
    root.join("etc/default/grub").is_file() && folder(&root).is_some() && tool(&root)
}

/// Whether GRUB can write to the drive, from what it is and what it lies on.
fn writable(system: &str, layers: &str) -> bool {
    let read_only = [
        "btrfs", "cpiofs", "romfs", "squashfs", "tarfs", "zfs", "f2fs",
    ];
    let hidden = |layer: &str| {
        ["lvm", "crypt", "mpath", "dm"].contains(&layer)
            || layer.starts_with("raid")
            || layer.starts_with("md")
    };
    !system.is_empty() && !read_only.contains(&system) && !layers.lines().map(str::trim).any(hidden)
}

fn remembers(folder: &Path) -> bool {
    let folder = folder.to_string_lossy();
    let ask = |what: &str| {
        control::run("findmnt", &["-nvo", what, "-T", &folder], LIMIT).unwrap_or_default()
    };
    let (system, source) = (ask("FSTYPE"), ask("SOURCE"));
    let layers = control::run("lsblk", &["-snro", "TYPE", source.trim()], LIMIT);
    layers.is_ok_and(|layers| writable(system.trim(), &layers))
}

fn choice(values: &HashMap<&str, &str>) -> Choice {
    let value = |key: &str| values.get(key).copied().unwrap_or_default();
    // GRUB waits five seconds when nothing is said.
    let wait = match value("wait") {
        "" => Some(5),
        number => match number.parse::<f64>() {
            Ok(number) if number < 0. => None,
            Ok(number) => Some(number as u32),
            Err(_) => Some(5),
        },
    };
    Choice {
        start: match value("start") {
            "" | "0" => Start::First,
            "saved" => Start::Last,
            other => Start::Other(other.to_owned()),
        },
        shown: matches!(value("style"), "" | "menu") && wait != Some(0),
        wait,
    }
}

fn status(root: &Path, remembers: bool) -> Result<Status, String> {
    let unreadable = "The settings for starting the computer could not be read.";
    let text = fs::read_to_string(root.join("etc/default/grub")).map_err(|_| unreadable)?;
    let printed = control::run("/bin/sh", &["-c", READ, "read", &base(root)], LIMIT)?;
    let values: HashMap<&str, &str> = printed
        .lines()
        .filter_map(|line| line.split_once('='))
        .collect();
    let notes = folder(root)
        .and_then(|folder| fs::read(folder.join("grubenv")).ok())
        .unwrap_or_default();
    let next = String::from_utf8_lossy(&notes)
        .lines()
        .find_map(|line| line.strip_prefix("next_entry=").map(str::to_owned))
        .filter(|next| !next.is_empty());
    Ok(Status {
        choice: choice(&values),
        remembers,
        own_files: values.get("files") == Some(&"true"),
        next,
        text,
        values: ["style", "wait", "start", "keep"]
            .map(|key| values.get(key).copied().unwrap_or_default().to_owned()),
    })
}

pub fn read() -> Result<Status, String> {
    let root = root();
    let remembers = folder(&root).is_some_and(|folder| remembers(&folder));
    status(&root, remembers)
}

/// The settings with the choice, and the values that must count afterwards.
/// What was not changed stays as it is written down.
fn plan(status: &Status, choice: &Choice) -> (String, String) {
    let old = &status.choice;
    let [mut style, mut wait, mut start, mut keep] = status.values.clone();
    if choice.shown != old.shown {
        style = if choice.shown { "menu" } else { "hidden" }.into();
    }
    if (choice.shown, choice.wait) != (old.shown, old.wait) {
        wait = match (choice.shown, choice.wait) {
            (false, _) => "0".into(),
            (true, None) => "-1".into(),
            (true, Some(seconds)) => seconds.max(1).to_string(),
        };
    }
    if choice.start != old.start {
        start = match &choice.start {
            Start::First => "0".into(),
            Start::Last => "saved".into(),
            Start::Other(id) => id.clone(),
        };
        if choice.start == Start::Last {
            keep = "true".into();
        } else if keep == "true" {
            keep = "false".into();
        }
    }
    let wanted = [style, wait, start, keep];
    let keys = [
        "GRUB_TIMEOUT_STYLE",
        "GRUB_TIMEOUT",
        "GRUB_DEFAULT",
        "GRUB_SAVEDEFAULT",
    ];
    let mut text = status.text.clone();
    for ((key, new), old) in keys.iter().zip(&wanted).zip(&status.values) {
        if new != old {
            text = set(&text, key, new);
        }
    }
    (text, wanted.join("|"))
}

/// Saves with `run`, which gets the arguments for `/bin/sh`.
fn save_with(
    root: &Path,
    status: &Status,
    choice: &Choice,
    fewer: bool,
    run: impl FnOnce(&[&str]) -> Result<String, String>,
) -> Result<Saved, String> {
    let (text, wanted) = plan(status, choice);
    let id = match &choice.start {
        Start::Other(id) if id.parse::<u32>().is_err() => id.as_str(),
        _ => "",
    };
    let said = run(&[
        "-c",
        SCRIPT,
        "computer-start",
        &base(root),
        &status.text,
        &text,
        &wanted,
        id,
        if fewer { "yes" } else { "no" },
    ])?;
    Ok(match said.split_once("lost\n") {
        Some((_, lines)) => Saved::Lost(menu::titles(lines)),
        None => Saved::Done,
    })
}

fn as_admin(arguments: &[&str]) -> Result<String, String> {
    let arguments: Vec<_> = ["/bin/sh"].iter().chain(arguments).copied().collect();
    control::run_with("pkexec", &arguments, None, ADMIN_LIMIT)
}

/// `fewer` agrees to a list without everything that is in it now.
pub fn save(status: &Status, choice: &Choice, fewer: bool) -> Result<Saved, String> {
    save_with(&root(), status, choice, fewer, as_admin)
}

/// Everything in the list. The file can only be read as administrator.
pub fn list() -> Result<Vec<Entry>, String> {
    let printed = as_admin(&["-c", LIST, "computer-start", &base(&root())])?;
    let entries = menu::entries(&printed);
    if entries.is_empty() {
        return Err("The list of systems could not be read.".into());
    }
    Ok(entries)
}

/// Starts this entry the next time only, or the usual one with `None`.
pub fn once(id: Option<&str>) -> Result<(), String> {
    let id = id.unwrap_or_default();
    as_admin(&["-c", NEXT, "computer-start", &base(&root()), id]).map(drop)
}

#[cfg(test)]
#[path = "boot/tests.rs"]
mod tests;
