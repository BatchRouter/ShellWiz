//! System snapshots through `timeshift`. Its settings file is readable, its
//! list of snapshots needs administrator rights.
//!
//! What runs is kept in a static, so closing the page does not lose it.
use crate::control::{self, Battery, Charge};
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, MutexGuard},
    thread,
    time::Duration,
};

const TIMESHIFT: &str = "/usr/bin/timeshift";
const CONFIG: &str = "/etc/timeshift/timeshift.json";
/// A first snapshot copies the whole system.
const LIMIT: Duration = Duration::from_secs(12 * 3600);

/// A script that can end with the list. The program calls it a failure when
/// there are no snapshots.
macro_rules! listing {
    ($script:literal) => {
        concat!(
            r#"
export LC_ALL=C
list() {
    printed=$("$tool" --list --scripted)
    code=$?
    printf '%s\n' "$printed"
    case $printed in *"No snapshots found"*) return 0 ;; esac
    return $code
}
"#,
            $script
        )
    };
}

const LIST: &str = listing!("tool=$1; list");
/// A change and the new list, under one password. The scripts are fixed and take
/// what varies as separate arguments.
const CHANGE: &str = listing!(r#"tool=$1; shift; "$tool" "$@" || exit; list"#);

/// Snapshots that are saved by themselves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Regular {
    pub often: &'static str,
    /// How the settings file calls it.
    level: &'static str,
    pub on: bool,
    pub keep: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Setup {
    Missing,
    /// No place for snapshots has been chosen yet.
    NotSetUp,
    Ready {
        /// `None` when the disk is not connected.
        place: Option<String>,
        schedule: Vec<Regular>,
    },
    Unreadable,
}

/// The system's folder. A debug build can be pointed at a made-up one, for tests.
fn made_up() -> Option<PathBuf> {
    cfg!(debug_assertions)
        .then(|| std::env::var_os("SHELLWIZ_BACKUP_ROOT"))
        .flatten()
        .map(PathBuf::from)
}

fn under(path: &str) -> PathBuf {
    match made_up() {
        Some(root) => root.join(path.trim_start_matches('/')),
        None => path.into(),
    }
}

/// The program as an argument.
fn program() -> String {
    under(TIMESHIFT).to_string_lossy().into_owned()
}

pub fn setup() -> Setup {
    if !under(TIMESHIFT).exists() {
        return Setup::Missing;
    }
    match std::fs::read_to_string(under(CONFIG)) {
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
    .map(|(often, level)| Regular {
        often,
        level,
        on: value(&format!("schedule_{level}")) == "true",
        keep: value(&format!("count_{level}")).parse().unwrap_or(1),
    })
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
    let device = std::fs::canonicalize(under("/dev/disk/by-uuid").join(uuid)).ok()?;
    let label = std::fs::read_dir(under("/dev/disk/by-label"))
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
        ["/bin/sh", "-c", LIST, "backup", &program()]
            .map(String::from)
            .into(),
    );
}

fn change(doing: &'static str, arguments: &[&str]) {
    let program = program();
    let mut all = vec!["/bin/sh", "-c", CHANGE, "backup", &program];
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

/// `$1` is the program and `$2` its settings file. Each of the others is a level,
/// `true` or `false`, and how many are kept. The program reads the new settings
/// when it lists the snapshots, and sets its own timers by them.
const SCHEDULE: &str = listing!(
    r#"
tool=$1 file=$2; shift 2
new=$(mktemp "$file.XXXXXX") && cat -- "$file" >"$new" || exit
trap 'rm -f -- "$new"' EXIT
for one; do
    level=${one%%:*} rest=${one#*:}
    for pair in "schedule_$level:${rest%%:*}" "count_$level:${rest#*:}"; do
        key=${pair%%:*} value=${pair#*:}
        sed -i "s/\(\"$key\" *: *\"\)[^\"]*\"/\1$value\"/" "$new"
        grep -q "\"$key\" *: *\"$value\"" "$new" || {
            echo "The settings of the snapshots look different than expected. Nothing was changed." >&2
            exit 3
        }
    done
done
chmod --reference="$file" "$new" && mv -f -- "$new" "$file" || exit
list
"#
);

/// Keeps this from now on.
pub fn keep(schedule: &[Regular]) {
    let (program, config) = (program(), under(CONFIG));
    let config = config.to_string_lossy();
    let mut all: Vec<String> = ["/bin/sh", "-c", SCHEDULE, "backup", &program, &config]
        .map(String::from)
        .into();
    all.extend(schedule.iter().map(argument));
    start("Saving how often. It may ask for your password.", all);
}

fn argument(one: &Regular) -> String {
    format!("{}:{}:{}", one.level, one.on, one.keep)
}

/// Looks once more that the snapshot is there, saves today if asked, and goes
/// back. `$1` is the program, `$2` the snapshot and `$3` whether to save first.
/// The boot loader stays as it is.
const RESTORE: &str = r#"
export LC_ALL=C
tool=$1 name=$2 first=$3
"$tool" --list --scripted | grep -qwF -- "$name" || {
    echo "SAY:That snapshot is no longer there, or its drive is not connected. Nothing was changed." >&2
    exit 3
}
if [ "$first" = yes ]; then
    "$tool" --create --scripted --comments "Before going back" || {
        echo "SAY:Today could not be saved first, so nothing was changed." >&2
        exit 4
    }
fi
printed=$("$tool" --restore --snapshot "$name" --skip-grub --scripted --yes) || {
    # It names the drive before it changes anything. It stops earlier when the
    # saved list of drives names them by label.
    case $printed in
    *"Backup Device"*)
        echo "SAY:Going back did not finish. Some system files may already have changed." >&2 ;;
    *)
        echo "SAY:Going back could not start, so nothing was changed. Try it in Timeshift." >&2 ;;
    esac
    exit 5
}
"#;

/// Whether there is power enough not to stop half way.
fn powered(battery: Option<Battery>) -> bool {
    battery.is_none_or(|battery| {
        matches!(battery.charge, Charge::Charging | Charge::PluggedIn)
            || battery.percent.is_some_and(|percent| percent > 30)
    })
}

fn battery() -> Option<Battery> {
    match made_up() {
        // The test box has a made-up file with the percent on the battery.
        Some(root) => std::fs::read_to_string(root.join("battery"))
            .ok()
            .map(|text| Battery {
                percent: text.trim().parse().ok(),
                charge: Charge::OnBattery,
            }),
        None => control::battery(),
    }
}

/// What must hold before anything is asked for. `help` is what the program
/// says it can do.
fn ready(help: &str, setup: &Setup, battery: Option<Battery>) -> Result<(), &'static str> {
    if !["--scripted", "--skip-grub", "--yes"]
        .iter()
        .all(|option| help.contains(option))
    {
        return Err("The installed version cannot go back from here.");
    }
    if !matches!(setup, Setup::Ready { place: Some(_), .. }) {
        return Err("The drive with the snapshots is not connected.");
    }
    if !powered(battery) {
        return Err("Plug in the computer first. Going back must not stop half way.");
    }
    Ok(())
}

/// The sentence the script chose, or what the system said about permission.
fn restore_reason(error: &str) -> String {
    let said = error.lines().rev().find_map(|line| line.split_once("SAY:"));
    match said {
        Some((_, sentence)) => sentence.to_owned(),
        None if error.contains("did not get permission") => error.to_owned(),
        None => "Going back did not finish. Some system files may already have changed.".into(),
    }
}

/// Goes back to a snapshot. The computer restarts by itself, so what runs stays
/// shown until then.
pub fn restore(name: &str, save_first: bool) {
    if !valid_name(name) {
        return;
    }
    {
        let mut state = shared();
        if state.doing.is_some() {
            return;
        }
        state.doing = Some("Going back. The computer restarts by itself. Do not turn it off.");
        state.error = None;
    }
    let name = name.to_owned();
    thread::spawn(move || {
        let program = program();
        let help = control::run(&program, &["--help"], Duration::from_secs(20));
        // Whether anything may have changed, which makes the shown list old.
        let mut ran = false;
        let result = ready(&help.unwrap_or_default(), &setup(), battery())
            .map_err(str::to_owned)
            .and_then(|()| {
                let first = if save_first { "yes" } else { "no" };
                let arguments = ["/bin/sh", "-c", RESTORE, "restore", &program, &name, first];
                control::run("pkexec", &arguments, LIMIT).map_err(|error| {
                    ran = !error.contains("did not get permission");
                    restore_reason(&error)
                })
            });
        let mut state = shared();
        state.doing = None;
        match result {
            // One kind of snapshot only counts after a restart it leaves to us.
            Ok(_) => {
                state.snapshots = None;
                state.error = Some("Done. Restart the computer if it does not by itself.".into());
            }
            Err(error) => {
                if ran {
                    state.snapshots = None;
                }
                state.error = Some(error);
            }
        }
    });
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
    fn going_back_needs_the_drive_and_power() {
        let help = "--scripted --yes --skip-grub";
        let here = Setup::Ready {
            place: Some("Backups".into()),
            schedule: vec![],
        };
        let away = Setup::Ready {
            place: None,
            schedule: vec![],
        };
        let on = |percent, charge| Some(Battery { percent, charge });
        assert!(ready(help, &here, None).is_ok());
        assert!(ready(help, &here, on(Some(31), Charge::OnBattery)).is_ok());
        assert!(ready(help, &here, on(Some(5), Charge::PluggedIn)).is_ok());
        assert!(ready(help, &here, on(Some(30), Charge::OnBattery)).is_err());
        assert!(ready(help, &here, on(None, Charge::Unknown)).is_err());
        assert!(ready(help, &away, None).is_err());
        assert!(ready("--yes", &here, None).is_err());
    }

    #[test]
    fn the_script_saves_today_and_leaves_the_boot_loader() {
        let folder = std::env::temp_dir().join(format!("restore-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (tool, calls) = (folder.join("tool"), folder.join("calls"));
        let name = "2026-01-08_12-00-00";
        let text = format!(
            "#!/bin/sh\necho \"$*\" >>'{}'\n[ \"$1\" != --list ] || echo '0 > {name}'\n",
            calls.display()
        );
        std::fs::write(&tool, text).unwrap();
        let run = |name: &str, first: &str| {
            let tool = tool.to_string_lossy();
            // Run through the shell, so the file needs no right to run.
            let script = RESTORE.replace("\"$tool\"", "sh \"$tool\"");
            let arguments = ["-c", &script, "restore", &tool, name, first];
            control::run("/bin/sh", &arguments, Duration::from_secs(5))
        };
        run(name, "yes").unwrap();
        assert_eq!(
            std::fs::read_to_string(&calls).unwrap(),
            format!(
                "--list --scripted\n--create --scripted --comments Before going back\n\
                 --restore --snapshot {name} --skip-grub --scripted --yes\n"
            )
        );
        let gone = run("2025-01-01_00-00-00", "no").unwrap_err();
        assert!(restore_reason(&gone).starts_with("That snapshot"));

        let failing = |says: &str| {
            let text =
                format!("[ \"$1\" = --list ] && echo '0 > {name}' && exit\n{says}\nexit 1\n");
            std::fs::write(&tool, text).unwrap();
            restore_reason(&run(name, "no").unwrap_err())
        };
        assert!(failing("").contains("nothing was changed"));
        assert!(failing("echo 'Backup Device: /dev/sdb1'").contains("already have changed"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// All levels, with only these on.
    fn levels(on: &[(&str, u32)]) -> Vec<Regular> {
        let all = [
            ("Every month", "monthly"),
            ("Every week", "weekly"),
            ("Every day", "daily"),
            ("Every hour", "hourly"),
            ("At every start", "boot"),
        ];
        all.map(|(often, level)| {
            let found = on.iter().find(|(name, _)| *name == level);
            Regular {
                often,
                level,
                on: found.is_some(),
                keep: found.map_or(1, |(_, keep)| *keep),
            }
        })
        .into()
    }

    #[test]
    fn no_snapshots_is_no_failure() {
        let run = |tool: &str| {
            let script = LIST.replace("\"$tool\"", tool);
            control::run(
                "/bin/sh",
                &["-c", &script, "backup", "x"],
                Duration::from_secs(5),
            )
        };
        let none = run("none() { echo 'No snapshots found'; return 1; }; none").unwrap();
        assert_eq!(parse_list(&none), []);
        run("broken() { echo 'The drive is full'; return 1; }; broken").unwrap_err();
    }

    #[test]
    fn how_often_is_written_and_read_again() {
        let folder = std::env::temp_dir().join(format!("schedule-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("settings.json");
        let mut parts = vec![
            r#"  "backup_device_uuid" : "ab-1""#.to_owned(),
            r#"  "do_first_run" : "false""#.into(),
            r#"  "exclude" : [ "/home/one/**" ]"#.into(),
        ];
        for level in ["monthly", "weekly", "daily", "hourly", "boot"] {
            parts.push(format!(r#"  "schedule_{level}" : "false""#));
            parts.push(format!(r#"  "count_{level}" : "1""#));
        }
        let before = format!("{{\n{}\n}}", parts.join(",\n"));
        std::fs::write(&file, &before).unwrap();
        let path = file.to_string_lossy();
        let run = |arguments: &[String]| {
            let mut all = vec!["-c", SCHEDULE, "backup", "/bin/true", &path];
            all.extend(arguments.iter().map(String::as_str));
            control::run("/bin/sh", &all, Duration::from_secs(5))
        };
        let wanted = levels(&[("weekly", 3), ("boot", 12)]);
        run(&wanted.iter().map(argument).collect::<Vec<_>>()).unwrap();
        let after = std::fs::read_to_string(&file).unwrap();
        let Setup::Ready { schedule, .. } = parse_setup(&after, |_| None) else {
            panic!("{after}");
        };
        assert_eq!(schedule, wanted);
        assert!(after.contains("/home/one/**"));

        // A file that is written in another way stays as it is.
        let error = run(&["yearly:true:2".into()]).unwrap_err();
        assert!(error.contains("Nothing was changed"), "{error}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), after);
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_settings_file_says_where_and_how_often() {
        let disk = |_: &str| Some("Backups".to_owned());
        let config = r#"{"backup_device_uuid":"ab-1","do_first_run":"false",
            "schedule_daily":"true","count_daily":"5","schedule_boot":"false"}"#;
        assert_eq!(
            parse_setup(config, disk),
            Setup::Ready {
                place: Some("Backups".into()),
                schedule: levels(&[("daily", 5)])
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
