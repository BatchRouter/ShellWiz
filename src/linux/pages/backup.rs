//! System snapshots through `timeshift`. Its settings file is readable, its
//! list of snapshots needs administrator rights.
//!
//! What runs is kept in a static, so closing the page does not lose it.
use crate::control;
use std::{
    path::Path,
    process::{Command, Stdio},
    sync::{Mutex, MutexGuard},
    thread,
    time::Duration,
};

const TIMESHIFT: &str = "/usr/bin/timeshift";
const CONFIG: &str = "/etc/timeshift/timeshift.json";
/// A first snapshot copies the whole system.
const LIMIT: Duration = Duration::from_secs(12 * 3600);
/// A change and the new list, under one password. The script is fixed and takes
/// what varies as separate arguments.
const CHANGE: &str =
    r#"/usr/bin/timeshift "$@" || exit; exec /usr/bin/timeshift --list --scripted"#;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setup {
    Missing,
    /// No place for snapshots has been chosen yet.
    NotSetUp,
    Ready {
        /// `None` when the disk is not connected.
        place: Option<String>,
        /// Such as "daily" with the number that is kept.
        schedule: Vec<(&'static str, String)>,
    },
    Unreadable,
}

pub fn setup() -> Setup {
    if !Path::new(TIMESHIFT).exists() {
        return Setup::Missing;
    }
    match std::fs::read_to_string(CONFIG) {
        Ok(text) => parse_setup(&text, disk_name),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Setup::NotSetUp,
        Err(_) => Setup::Unreadable,
    }
}

fn parse_setup(text: &str, disk: impl Fn(&str) -> Option<String>) -> Setup {
    let Ok(config) = serde_json::from_str::<serde_json::Value>(text) else {
        return Setup::Unreadable;
    };
    let value = |key: &str| config.get(key).and_then(|v| v.as_str()).unwrap_or_default();
    let device = value("backup_device_uuid");
    if device.is_empty() || value("do_first_run") == "true" {
        return Setup::NotSetUp;
    }
    let schedule = [
        ("Every month", "monthly"),
        ("Every week", "weekly"),
        ("Every day", "daily"),
        ("Every hour", "hourly"),
        ("At every start", "boot"),
    ]
    .into_iter()
    .filter(|(_, level)| value(&format!("schedule_{level}")) == "true")
    .map(|(name, level)| (name, value(&format!("count_{level}")).to_owned()))
    .collect();
    Setup::Ready {
        place: disk(device),
        schedule,
    }
}

/// The disk's own label, or its device name.
fn disk_name(uuid: &str) -> Option<String> {
    if !uuid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    let device = std::fs::canonicalize(Path::new("/dev/disk/by-uuid").join(uuid)).ok()?;
    let label = std::fs::read_dir("/dev/disk/by-label")
        .ok()
        .and_then(|entries| {
            entries.flatten().find(|entry| {
                std::fs::canonicalize(entry.path()).is_ok_and(|target| target == device)
            })
        })
        .map(|entry| entry.file_name().to_string_lossy().replace("\\x20", " "));
    label.or_else(|| Some(device.file_name()?.to_string_lossy().into_owned()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    /// The date and time, which is also how `timeshift` names it.
    pub name: String,
    pub comment: String,
}

fn valid_name(name: &str) -> bool {
    name.len() == 19
        && name.bytes().enumerate().all(|(at, b)| match at {
            4 | 7 | 13 | 16 => b == b'-',
            10 => b == b'_',
            _ => b.is_ascii_digit(),
        })
}

/// Lines such as `0    >  2026-01-08_12-00-00  O D   Comment`.
fn parse_list(printed: &str) -> Vec<Snapshot> {
    let comment_at = printed
        .lines()
        .find(|line| line.starts_with("Num"))
        .and_then(|header| header.find("Description"));
    let mut found: Vec<_> = printed
        .lines()
        .filter_map(|line| {
            let name = line.split_whitespace().find(|word| valid_name(word))?;
            line.starts_with(|c: char| c.is_ascii_digit())
                .then(|| Snapshot {
                    name: name.to_owned(),
                    comment: comment_at
                        .and_then(|at| line.get(at..))
                        .unwrap_or_default()
                        .trim()
                        .to_owned(),
                })
        })
        .collect();
    // Newest first.
    found.sort_by(|a, b| b.name.cmp(&a.name));
    found
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// What runs now.
    pub doing: Option<&'static str>,
    pub error: Option<String>,
    /// `None` until asked for.
    pub snapshots: Option<Vec<Snapshot>>,
}

static STATE: Mutex<State> = Mutex::new(State {
    doing: None,
    error: None,
    snapshots: None,
});

fn shared() -> MutexGuard<'static, State> {
    STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn state() -> State {
    shared().clone()
}

fn start(doing: &'static str, arguments: Vec<String>) {
    {
        let mut state = shared();
        if state.doing.is_some() {
            return;
        }
        state.doing = Some(doing);
        state.error = None;
    }
    thread::spawn(move || {
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        let result = control::run("pkexec", &arguments, LIMIT);
        let mut state = shared();
        state.doing = None;
        match result {
            Ok(printed) => state.snapshots = Some(parse_list(&printed)),
            Err(error) => {
                // A change may have gone half way, so the old list is not shown.
                state.snapshots = None;
                state.error = Some(plain_reason(&error));
            }
        }
    });
}

/// `timeshift` prints much before it says what failed, so keep the last line.
fn plain_reason(error: &str) -> String {
    let line = error
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.chars().all(|c| c == '-'))
        .unwrap_or("It gave no reason.");
    line.trim_start_matches("E: ").to_owned()
}

pub fn list() {
    start(
        "Reading the snapshots. It may ask for your password.",
        [TIMESHIFT, "--list", "--scripted"]
            .map(String::from)
            .to_vec(),
    );
}

fn change(doing: &'static str, arguments: &[&str]) {
    let mut all = vec!["/bin/sh", "-c", CHANGE, "backup"];
    all.extend(arguments);
    start(doing, all.into_iter().map(String::from).collect());
}

/// One line, short, and never read as an option.
fn clean_comment(typed: &str) -> String {
    let text: String = typed
        .chars()
        .filter(|c| !c.is_control())
        .take(100)
        .collect();
    text.trim().trim_start_matches('-').trim().to_owned()
}

pub fn create(comment: &str) {
    let comment = clean_comment(comment);
    let mut arguments = vec!["--create", "--scripted"];
    if !comment.is_empty() {
        arguments.extend(["--comments", &comment]);
    }
    change(
        "Saving a snapshot. This can take many minutes. Keep the computer on.",
        &arguments,
    );
}

pub fn delete(name: &str) {
    if valid_name(name) {
        change(
            "Deleting the snapshot",
            &["--delete", "--scripted", "--snapshot", name],
        );
    }
}

/// The installed programs for what this page does not do itself.
#[derive(Clone, Copy)]
pub enum Program {
    Snapshots,
    Files,
}

impl Program {
    fn command(self) -> &'static str {
        match self {
            Self::Snapshots => "/usr/bin/timeshift-launcher",
            Self::Files => "/usr/bin/mintbackup",
        }
    }

    pub fn installed(self) -> bool {
        Path::new(self.command()).exists()
    }

    pub fn open(self) -> Result<(), String> {
        let mut child = Command::new(self.command())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "The program could not be opened.".to_owned())?;
        // Collects it when it ends.
        thread::spawn(move || child.wait());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_file_says_where_and_how_often() {
        let disk = |_: &str| Some("Backups".to_owned());
        let config = r#"{"backup_device_uuid":"ab-1","do_first_run":"false",
            "schedule_daily":"true","count_daily":"5","schedule_boot":"false"}"#;
        assert_eq!(
            parse_setup(config, disk),
            Setup::Ready {
                place: Some("Backups".into()),
                schedule: vec![("Every day", "5".into())]
            }
        );
        let fresh = r#"{"backup_device_uuid":"","do_first_run":"true"}"#;
        assert_eq!(parse_setup(fresh, disk), Setup::NotSetUp);
        assert_eq!(parse_setup("{", disk), Setup::Unreadable);
    }

    #[test]
    fn snapshots_are_listed_newest_first() {
        let printed = "Device : /dev/x\n\
            Num     Name                 Tags  Description  \n\
            ------------------------------------------------\n\
            0    >  2026-01-08_12-00-00  O     A Before the change\n\
            1    >  2026-02-09_07-30-00  D W   \n";
        let found = parse_list(printed);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "2026-02-09_07-30-00");
        assert_eq!(found[0].comment, "");
        assert_eq!(found[1].comment, "A Before the change");
        assert!(parse_list("No snapshots on this device").is_empty());
    }

    #[test]
    fn names_and_comments_cannot_become_options() {
        assert!(valid_name("2026-01-08_12-00-00"));
        assert!(!valid_name("--delete-all-------"));
        assert!(!valid_name("2026-01-08"));
        assert_eq!(clean_comment(" -- yes\n"), "yes");
        assert_eq!(clean_comment(&"a".repeat(300)).len(), 100);
        assert_eq!(
            plain_reason("lots\nE: No space left\n---\n"),
            "No space left"
        );
    }
}
