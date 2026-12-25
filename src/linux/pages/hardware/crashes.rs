//! Programs that stopped by themselves. Only their names and times are read,
//! never what was in their memory.
use super::super::report::Crash;
use super::{at, entries};
use crate::control;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

const MOST: usize = 20;

/// The list of `coredumpctl`, whose times are in millionths of a second.
fn dumps(json: &str) -> Vec<(String, u64)> {
    let rows: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
    rows.iter()
        .filter_map(|row| {
            let program = Path::new(row.get("exe")?.as_str()?).file_name()?;
            let time = row.get("time")?.as_u64()? / 1_000_000;
            Some((program.to_string_lossy().into_owned(), time))
        })
        .collect()
}

/// `_usr_bin_name.1000.crash` is about `name`.
fn program(file: &str) -> Option<&str> {
    let path = file.strip_suffix(".crash")?;
    let path = path.rsplit_once('.').map_or(path, |(path, _)| path);
    // Underscores stand for slashes, so the folders in front are cut away.
    let known = ["_usr_bin_", "_usr_sbin_", "_usr_libexec_", "_bin_"];
    let name = known
        .iter()
        .find_map(|folder| path.strip_prefix(folder))
        .or_else(|| path.rsplit('_').next())?;
    (!name.is_empty()).then_some(name)
}

fn when(time: u64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let seconds = time as libc::time_t;
    // SAFETY: both pointers are valid for the call, and zero is a valid `tm`.
    let mut parts: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&seconds, &mut parts) }.is_null() {
        return String::new();
    }
    let month = MONTHS
        .get(parts.tm_mon as usize)
        .copied()
        .unwrap_or_default();
    let (day, year) = (parts.tm_mday, parts.tm_year + 1900);
    format!(
        "{day} {month} {year}, {:02}:{:02}",
        parts.tm_hour, parts.tm_min
    )
}

/// `None` when the system keeps no list.
pub fn read() -> Option<Vec<Crash>> {
    let listed = control::run(
        "coredumpctl",
        &["list", "--json=short", "--no-pager"],
        Duration::from_secs(5),
    );
    // It fails with a sentence when the list is empty.
    let has_tool = !matches!(&listed, Err(error) if error.ends_with("is not installed."));
    let folder = at("var/crash");
    if !has_tool && !folder.is_dir() {
        return None;
    }
    let mut found = listed.map(|json| dumps(&json)).unwrap_or_default();
    for (file, path) in entries(&folder) {
        let changed = std::fs::metadata(path).and_then(|data| data.modified());
        let time = changed
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok());
        if let (Some(name), Some(time)) = (program(&file), time) {
            found.push((name.to_owned(), time.as_secs()));
        }
    }
    found.sort_by_key(|(_, time)| std::cmp::Reverse(*time));
    found.truncate(MOST);
    Some(
        found
            .into_iter()
            .map(|(program, time)| Crash {
                program,
                time,
                when: when(time),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crashes_are_named_without_their_paths() {
        let json = r#"[{"time":5000000,"exe":"/home/anna/bin/tool","sig":11},{"time":1}]"#;
        assert_eq!(dumps(json), [("tool".to_owned(), 5)]);
        assert!(dumps("No coredumps found.").is_empty());
        assert_eq!(program("_usr_bin_some-app.1000.crash"), Some("some-app"));
        assert_eq!(program("_opt_thing_run.0.crash"), Some("run"));
        assert_eq!(program("notes.txt"), None);
    }
}
