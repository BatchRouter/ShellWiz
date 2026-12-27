//! Which apps keep the processor busy. No battery tells who uses it, and this
//! comes closest.
use crate::catalog::desktop_entry::{self, Index};
use crate::panels::battery::Busy;
use crate::surfaces::part_of_the_system;
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// How many apps are named.
const MOST: usize = 3;
/// They run a script, whose own name says more.
const RUNNERS: [&str; 7] = ["python", "bash", "sh", "dash", "perl", "node", "ruby"];
const SYSTEM: &str = "System";

/// Time that every process has used since it started.
#[derive(Default)]
pub struct Watch {
    before: HashMap<(u32, u64), u64>,
    total: u64,
}

struct Process {
    /// The number is used again later, the time it started is not.
    id: (u32, u64),
    used: u64,
    folder: PathBuf,
    own_name: String,
}

impl Watch {
    /// What was busy since the last look. Nothing the first time.
    pub fn look(&mut self) -> Option<Vec<Busy>> {
        let total = crate::widgets::counters().total;
        let processes = processes();
        let passed = total.saturating_sub(self.total);
        let first = self.before.is_empty();
        let used: Vec<_> = processes
            .iter()
            .filter_map(|process| {
                // One that is new has used all its time since then.
                let before = self.before.get(&process.id).copied().unwrap_or(0);
                Some((process, process.used.checked_sub(before)?))
            })
            .filter(|(_, used)| *used > 0)
            .collect();
        let found = (!first && passed > 0).then(|| {
            let index = desktop_entry::index();
            let me = unsafe { libc::getuid() };
            let named = used
                .iter()
                .map(|(process, used)| (name(&index, process, me), *used));
            busiest(named, passed)
        });
        self.total = total;
        self.before = processes.iter().map(|p| (p.id, p.used)).collect();
        found
    }
}

/// Adds up the processes of an app. Less than one percent is not worth a row.
fn busiest(used: impl Iterator<Item = (String, u64)>, passed: u64) -> Vec<Busy> {
    let mut apps: HashMap<String, u64> = HashMap::new();
    for (name, used) in used {
        *apps.entry(name).or_default() += used;
    }
    let mut apps: Vec<_> = apps
        .into_iter()
        .map(|(name, used)| Busy {
            name,
            percent: (used * 100 / passed).min(100) as u8,
        })
        .filter(|app| app.percent > 0)
        .collect();
    apps.sort_by(|a, b| b.percent.cmp(&a.percent).then(a.name.cmp(&b.name)));
    apps.truncate(MOST);
    apps
}

fn processes() -> Vec<Process> {
    fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|folder| {
            let pid = folder.file_name().to_str()?.parse().ok()?;
            let folder = folder.path();
            let (own_name, used, started) = times(&fs::read_to_string(folder.join("stat")).ok()?)?;
            Some(Process {
                id: (pid, started),
                used,
                folder,
                own_name,
            })
        })
        .collect()
}

/// The name of a process, the time it has used, and when it started.
fn times(stat: &str) -> Option<(String, u64, u64)> {
    // The name can contain spaces and brackets.
    let (start, fields) = stat.rsplit_once(')')?;
    let (_, name) = start.split_once('(')?;
    let fields: Vec<&str> = fields.split_whitespace().collect();
    // Counted from the state, which is field 3.
    let number = |field: usize| fields.get(field - 3)?.parse::<u64>().ok();
    Some((name.to_owned(), number(14)? + number(15)?, number(22)?))
}

fn name(index: &Index, process: &Process, me: u32) -> String {
    let theirs = fs::metadata(&process.folder).is_ok_and(|folder| folder.uid() == me);
    let program = fs::read_link(process.folder.join("exe")).ok();
    let Some(program) = program.filter(|_| theirs) else {
        return SYSTEM.into();
    };
    called(index, &program, &process.own_name)
}

fn called(index: &Index, program: &Path, own_name: &str) -> String {
    let file = program.file_name().unwrap_or_default().to_string_lossy();
    // The system adds this to a file that an update has replaced.
    let file = file.trim_end_matches(" (deleted)");
    let plain = file.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    if RUNNERS.contains(&plain) {
        return own_name.to_owned();
    }
    if part_of_the_system(file) {
        return SYSTEM.into();
    }
    index
        .for_window(file, Some(program))
        .map_or_else(|| file.to_owned(), |entry| entry.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_times_of_a_process_are_found_behind_any_name() {
        let stat = "42 (a (b) c) S 1 42 42 0 -1 4194560 100 0 0 0 7 5 0 0 20 0 1 0 900 1 2";
        assert_eq!(times(stat), Some(("a (b) c".into(), 12, 900)));
        assert_eq!(times("42 (a) S 1"), None);
        assert_eq!(times(""), None);
    }

    #[test]
    fn an_app_is_all_its_processes_and_the_idle_ones_are_left_out() {
        let used = [
            ("Browser", 30),
            ("Idle", 1),
            ("Mail", 40),
            ("Browser", 30),
            ("Music", 20),
            ("Notes", 10),
        ];
        let used = used.into_iter().map(|(name, used)| (name.to_owned(), used));
        let found = busiest(used, 200);
        let found: Vec<_> = found.iter().map(|b| (b.name.as_str(), b.percent)).collect();
        assert_eq!(found, [("Browser", 30), ("Mail", 20), ("Music", 10)]);
    }

    #[test]
    fn a_script_has_its_own_name_and_a_program_that_of_its_file() {
        let index = Index::load(&[], &desktop_entry::Environment::current());
        let called = |program: &str| called(&index, Path::new(program), "backup");
        assert_eq!(called("/usr/bin/python3.12"), "backup");
        assert_eq!(called("/opt/notes/notes"), "notes");
        assert_eq!(called("/opt/notes/notes (deleted)"), "notes");
        assert_eq!(called("/usr/bin/shellwiz"), SYSTEM);
    }

    #[test]
    fn the_first_look_knows_nothing_yet() {
        let mut watch = Watch::default();
        assert!(watch.look().is_none());
        assert!(!watch.before.is_empty());
    }
}
