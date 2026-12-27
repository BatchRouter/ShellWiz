//! What the update manager is set to, and its history.

use super::*;

/// How the update manager is set up. `None` for what this system does not have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub automatic: Option<bool>,
    pub remove_old: Option<bool>,
    pub apps: Option<bool>,
    pub add_ons: Option<bool>,
    /// Minutes between checks, or `Some(None)` for never.
    pub check_every: Option<Option<u32>>,
    pub quiet: Option<bool>,
    pub security_only: Option<bool>,
    pub skipped: Option<Vec<String>>,
    pub history: Vec<Past>,
    pub sources: bool,
}

/// A switch of the update manager, by its GSettings key.
pub const APPS: &str = "auto-update-flatpaks";

pub const ADD_ONS: &str = "auto-update-cinnamon-spices";

pub const QUIET: &str = "tracker-disable-notifications";

pub const SECURITY_ONLY: &str = "tracker-security-only";

pub fn options() -> Options {
    let flag = |key: &str| {
        if !control::has_key(MINT, key) {
            return None;
        }
        control::get(MINT, key).ok().map(|value| value == "true")
    };
    let automation = Path::new(AUTOMATION).exists();
    // The update manager marks each automation with a file.
    let marked = |name: &str| {
        automation.then(|| {
            Path::new(&format!(
                "/var/lib/linuxmint/mintupdate-automatic-{name}-enabled"
            ))
            .exists()
        })
    };
    let number = |key: &str| control::get(MINT, key).ok()?.parse::<u32>().ok();
    let check_every = flag("refresh-schedule-enabled").map(|on| {
        let part = |key| number(key).unwrap_or(0);
        on.then(|| {
            part("autorefresh-days") * 24 * 60
                + part("autorefresh-hours") * 60
                + part("autorefresh-minutes")
        })
    });
    Options {
        automatic: marked("upgrades"),
        remove_old: marked("removals"),
        apps: flag(APPS),
        add_ons: flag(ADD_ONS),
        check_every,
        quiet: flag(QUIET),
        security_only: flag(SECURITY_ONLY),
        skipped: skipped(),
        history: parse_history(&std::fs::read_to_string(HISTORY).unwrap_or_default()),
        sources: Path::new(super::APT_GET).exists(),
    }
}

fn save(key: &str, value: &str) -> Result<(), String> {
    control::set(MINT, key, value).map_err(|_| "This setting could not be saved.".to_owned())
}

pub fn set_flag(key: &str, on: bool) -> Result<(), String> {
    save(key, if on { "true" } else { "false" })
}

pub fn set_check_every(minutes: Option<u32>) -> Result<(), String> {
    if let Some(minutes) = minutes {
        save("autorefresh-days", &(minutes / (24 * 60)).to_string())?;
        save("autorefresh-hours", &(minutes / 60 % 24).to_string())?;
        save("autorefresh-minutes", &(minutes % 60).to_string())?;
    }
    save(
        "refresh-schedule-enabled",
        if minutes.is_some() { "true" } else { "false" },
    )
}

/// The skip list as the automatic installer reads it, one entry a line.
fn skip_lines() -> String {
    skipped()
        .unwrap_or_default()
        .iter()
        .filter(|entry| valid_entry(entry))
        .map(|entry| format!("{entry}\n"))
        .collect()
}

pub fn set_automatic(on: bool) -> Result<(), String> {
    let limit = Duration::from_secs(600);
    if on {
        control::run_with(
            "pkexec",
            &["/bin/sh", "-c", AUTOMATIC_ON],
            Some(skip_lines().as_bytes()),
            limit,
        )
        .map(drop)
    } else {
        control::run_as_admin(AUTOMATION, &["upgrade", "disable"]).map(drop)
    }
}

pub fn set_remove_old(on: bool) -> Result<(), String> {
    let action = if on { "enable" } else { "disable" };
    control::run_as_admin(AUTOMATION, &["autoremove", action]).map(drop)
}

/// A package name or pattern, or `name=version`.
pub fn valid_entry(entry: &str) -> bool {
    !entry.is_empty()
        && entry.len() <= 200
        && !entry.starts_with('-')
        && entry
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+.-*?[]!=:~_@".contains(c))
}

pub(super) fn printed_list(entries: &[String]) -> String {
    let entries: Vec<_> = entries
        .iter()
        .filter(|entry| valid_entry(entry))
        .map(|entry| format!("'{entry}'"))
        .collect();
    format!("[{}]", entries.join(", "))
}

pub fn set_skipped(entries: Vec<String>) -> Result<(), String> {
    save(SKIPPED, &printed_list(&entries))?;
    // Automatic installs read their own copy, which needs a password to change.
    let result = match std::fs::read_to_string(SKIP_FILE) {
        Ok(text) if file_entries(&text).ne(entries.iter().cloned()) => control::run_with(
            "pkexec",
            &[AUTOMATION, "blacklist", "enable"],
            Some(skip_lines().as_bytes()),
            Duration::from_secs(600),
        )
        .map(drop),
        _ => Ok(()),
    };
    shared().read_at = None;
    result
}

/// Opens our own page for them in the settings window.
pub fn open_sources() -> Result<(), String> {
    let failed = || "The page could not be opened.".to_owned();
    let mut child = Command::new(std::env::current_exe().map_err(|_| failed())?)
        .args(["--settings", "sources"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| failed())?;
    thread::spawn(move || child.wait());
    Ok(())
}

/// One past change to the installed software.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Past {
    pub when: String,
    /// Such as "3 updated, 1 removed".
    pub what: String,
    pub names: String,
}

const MOST_PAST: usize = 15;

/// Reads `apt`'s own log, newest first.
pub(super) fn parse_history(log: &str) -> Vec<Past> {
    let mut found: Vec<Past> = log
        .split("\n\n")
        .filter_map(|block| {
            let when = block
                .lines()
                .find_map(|line| line.strip_prefix("Start-Date: "))?;
            let (date, time) = when.split_once("  ")?;
            let (mut what, mut names) = (Vec::new(), Vec::new());
            for (key, word) in [
                ("Upgrade: ", "updated"),
                ("Install: ", "added"),
                ("Downgrade: ", "put back"),
                ("Remove: ", "removed"),
                ("Purge: ", "removed"),
            ] {
                let Some(list) = block.lines().find_map(|line| line.strip_prefix(key)) else {
                    continue;
                };
                let packages: Vec<_> = list
                    .split("), ")
                    .filter_map(|entry| entry.split([':', ' ']).next())
                    .collect();
                what.push(format!("{} {word}", packages.len()));
                names.extend(packages);
            }
            (!what.is_empty()).then(|| Past {
                when: format!("{date} {}", time.get(..5).unwrap_or(time)),
                what: what.join(", "),
                names: names.join(", "),
            })
        })
        .collect();
    found.reverse();
    found.truncate(MOST_PAST);
    found
}
