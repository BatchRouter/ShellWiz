//! Which apps keep the processor busy. No battery tells who uses it, and this
//! comes closest.
use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{
            GetProcessTimes, GetSystemTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        },
    },
};

/// How many apps are named.
const MOST: usize = 3;

/// Processor time by process, and of the whole computer, at the last look.
#[derive(Default)]
struct Before {
    used: HashMap<(u32, u64), u64>,
    total: u64,
}

static BEFORE: Mutex<Option<Before>> = Mutex::new(None);

fn number(time: FILETIME) -> u64 {
    u64::from(time.dwHighDateTime) << 32 | u64::from(time.dwLowDateTime)
}

fn total() -> u64 {
    let (mut idle, mut kernel, mut user) = Default::default();
    // SAFETY: three rooms of this function.
    unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
    // The time of the kernel includes the idle time.
    number(kernel) + number(user)
}

/// The time a process started and the time it has used. Those of other people
/// and of the system cannot be opened.
fn times(id: u32) -> Option<(u64, u64)> {
    // SAFETY: closed below.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
    if process.is_null() {
        return None;
    }
    let (mut start, mut end, mut kernel, mut user) = Default::default();
    // SAFETY: the process is open, and the rooms are of this function.
    let read = unsafe { GetProcessTimes(process, &mut start, &mut end, &mut kernel, &mut user) };
    // SAFETY: opened above.
    unsafe { CloseHandle(process) };
    (read != 0).then(|| (number(start), number(kernel) + number(user)))
}

/// Number, start, time used and the name of the program without its ending.
fn processes() -> Vec<((u32, u64), u64, String)> {
    let mut found = Vec::new();
    // SAFETY: closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return found;
    }
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: the snapshot is open and the entry says its size.
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) };
    while more != 0 {
        if let Some((start, used)) = times(entry.th32ProcessID) {
            let end = entry.szExeFile.iter().position(|unit| *unit == 0);
            let name = String::from_utf16_lossy(&entry.szExeFile[..end.unwrap_or(0)]);
            let name = name.strip_suffix(".exe").unwrap_or(&name).to_owned();
            found.push(((entry.th32ProcessID, start), used, name));
        }
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot, &mut entry) };
    }
    // SAFETY: opened above.
    unsafe { CloseHandle(snapshot) };
    found
}

/// What was busy since the last look. Nothing the first time.
pub fn look() -> Vec<(String, u8)> {
    let now = processes();
    let total = total();
    let mut kept = BEFORE.lock().unwrap_or_else(PoisonError::into_inner);
    let found = kept.as_ref().map(|before| {
        let used = now.iter().filter_map(|(id, used, name)| {
            // One that is new has used all its time since then.
            let earlier = before.used.get(id).copied().unwrap_or(0);
            Some((name.clone(), used.checked_sub(earlier)?))
        });
        busiest(used, total.saturating_sub(before.total))
    });
    *kept = Some(Before {
        used: now.iter().map(|(id, used, _)| (*id, *used)).collect(),
        total,
    });
    found.unwrap_or_default()
}

/// Adds up the processes of an app. Less than one percent is not worth a row.
fn busiest(used: impl Iterator<Item = (String, u64)>, passed: u64) -> Vec<(String, u8)> {
    let mut apps: HashMap<String, u64> = HashMap::new();
    for (name, used) in used {
        *apps.entry(name).or_default() += used;
    }
    let mut apps: Vec<_> = apps
        .into_iter()
        .filter_map(|(name, used)| {
            let percent = used.saturating_mul(100).checked_div(passed)?.min(100) as u8;
            (percent > 0).then_some((name, percent))
        })
        .collect();
    apps.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    apps.truncate(MOST);
    apps
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_all_its_processes_and_the_idle_ones_are_left_out() {
        let used = [("browser", 30), ("idle", 1), ("mail", 40), ("browser", 30)];
        let used = used.map(|(name, used)| (name.to_owned(), used));
        let found = busiest(used.into_iter(), 200);
        assert_eq!(found, [("browser".into(), 30), ("mail".into(), 20)]);
        assert!(busiest([("a".to_owned(), 1)].into_iter(), 0).is_empty());
    }

    #[test]
    fn this_program_is_among_the_processes() {
        let me = std::process::id();
        assert!(processes().iter().any(|((id, _), ..)| *id == me));
    }
}
