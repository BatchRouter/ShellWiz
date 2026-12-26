//! Apps that start at sign-in: the `Run` keys and the two Startup folders.
use super::wide_path;
use crate::reg::{self, Key, wide};
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, WAIT_OBJECT_0},
    System::{
        Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_BINARY},
        SystemInformation::GetSystemTimeAsFileTime,
        Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
    },
    UI::{
        Shell::{
            FOLDERID_CommonPrograms, FOLDERID_CommonStartup, FOLDERID_Programs, FOLDERID_Startup,
            SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SHGetKnownFolderPath,
            ShellExecuteExW,
        },
        WindowsAndMessaging::SW_HIDE,
    },
};

/// Windows has no delay for these.
pub const DELAYS: &[u32] = &[];

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
// Where Task Manager and the settings of Windows keep what they turned off.
// Windows does not document it: a first byte of 3 is off, 2 or 6 is on.
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
pub const OPTION: &str = "--approve-startup";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Startup {
    /// Where it is, a colon and its name there.
    pub file: String,
    pub name: String,
    pub detail: String,
    pub on: bool,
    pub own: bool,
    pub delay: u32,
}

/// One of the places that start something.
#[derive(Clone, Copy)]
struct Place {
    id: &'static str,
    /// Its name below `StartupApproved`.
    approved: &'static str,
    /// For everyone, so changing it needs permission.
    everyone: bool,
}

const PLACES: [Place; 5] = [
    place("run", "Run", false),
    place("folder", "StartupFolder", false),
    place("machine", "Run", true),
    place("machine32", "Run32", true),
    place("common", "StartupFolder", true),
];

const fn place(id: &'static str, approved: &'static str, everyone: bool) -> Place {
    Place {
        id,
        approved,
        everyone,
    }
}

fn known_folder(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    let mut text = std::ptr::null_mut();
    // SAFETY: the text is freed below, also when the call failed.
    let answer = unsafe { SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut text) };
    let path = (answer == 0 && !text.is_null()).then(|| {
        // SAFETY: the answer ends with zero.
        let length = (0..)
            .take_while(|&at| unsafe { *text.add(at) } != 0)
            .count();
        // SAFETY: that many are there.
        let units = unsafe { std::slice::from_raw_parts(text, length) };
        PathBuf::from(String::from_utf16_lossy(units))
    });
    // SAFETY: from the call above.
    unsafe { windows_sys::Win32::System::Com::CoTaskMemFree(text.cast()) };
    path
}

fn on(approved: Option<&[u8]>) -> bool {
    approved.and_then(|bytes| bytes.first()) != Some(&3)
}

/// The twelve bytes that say on or off, and since when it is off.
fn approval(on: bool, now: FILETIME) -> [u8; 12] {
    let mut bytes = [0; 12];
    bytes[0] = if on { 2 } else { 3 };
    if !on {
        bytes[4..8].copy_from_slice(&now.dwLowDateTime.to_le_bytes());
        bytes[8..].copy_from_slice(&now.dwHighDateTime.to_le_bytes());
    }
    bytes
}

fn approve(root: HKEY, below: &str, place: &str, name: &str, on: bool) -> Result<(), String> {
    let mut now = FILETIME::default();
    // SAFETY: a room of this function.
    unsafe { GetSystemTimeAsFileTime(&mut now) };
    let key = format!(r"{below}\{place}");
    reg::set(root, &key, name, REG_BINARY, &approval(on, now))
}

fn approved(root: HKEY, place: &str, name: &str) -> bool {
    let key = Key::open(root, &format!(r"{APPROVED}\{place}"), 0);
    on(key.and_then(|key| key.bytes(name)).as_deref())
}

fn root(place: Place) -> HKEY {
    if place.everyone {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    }
}

/// The names and commands in one place.
fn entries(place: Place) -> Vec<(String, String)> {
    let folder = |id| {
        let files = known_folder(id).and_then(|folder| fs::read_dir(folder).ok());
        let files = files.into_iter().flatten().flatten();
        files
            .filter_map(|file| file.file_name().into_string().ok())
            .filter(|name| !name.eq_ignore_ascii_case("desktop.ini"))
            .map(|name| (name, String::new()))
            .collect()
    };
    let key = |path| {
        let Some(key) = Key::open(root(place), path, 0) else {
            return Vec::new();
        };
        let names = key.names().into_iter().filter(|name| !name.is_empty());
        names
            .filter_map(|name| Some((name.clone(), key.text(&name)?)))
            .collect()
    };
    match place.id {
        "folder" => folder(&FOLDERID_Startup),
        "common" => folder(&FOLDERID_CommonStartup),
        "machine32" => key(RUN_32),
        _ => key(RUN),
    }
}

fn entry(place: Place, name: String, command: String) -> Startup {
    let in_folder = place.approved == "StartupFolder";
    let shown = if in_folder {
        Path::new(&name)
            .file_stem()
            .map_or_else(|| name.clone(), |stem| stem.to_string_lossy().into_owned())
    } else {
        name.clone()
    };
    let detail = match (place.everyone, in_folder) {
        (true, _) => "For everyone. Changing it asks for permission.".into(),
        (false, true) => "In your Startup folder".into(),
        (false, false) => command,
    };
    Startup {
        on: approved(root(place), place.approved, &name),
        file: format!("{}:{name}", place.id),
        name: shown,
        detail,
        own: !place.everyone,
        delay: 0,
    }
}

pub fn startup() -> Vec<Startup> {
    let mut found: Vec<_> = PLACES
        .into_iter()
        .flat_map(|place| {
            let entries = entries(place).into_iter();
            entries.map(move |(name, command)| entry(place, name, command))
        })
        .collect();
    found.sort_by_key(|entry| entry.name.to_lowercase());
    found
}

fn parts(file: &str) -> Result<(Place, &str), String> {
    let gone = || "This entry is no longer there.".to_owned();
    let (id, name) = file.split_once(':').ok_or_else(gone)?;
    let place = PLACES.into_iter().find(|place| place.id == id);
    Ok((place.ok_or_else(gone)?, name))
}

pub fn set_startup(file: &str, on: bool) -> Result<(), String> {
    let (place, name) = parts(file)?;
    if place.everyone {
        elevated(place.approved, name, on)
    } else {
        approve(HKEY_CURRENT_USER, APPROVED, place.approved, name, on)
    }
}

/// Runs this program once more with administrator rights, only for this change.
fn elevated(place: &str, name: &str, on: bool) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let state = if on { "on" } else { "off" };
    let parameters = wide(&format!("{OPTION} {place} {state} {}", quoted(name)));
    let program = wide_path(&program);
    let mut ask = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: windows_sys::core::w!("runas"),
        lpFile: program.as_ptr(),
        lpParameters: parameters.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    let refused = || "Nothing was changed, because permission was not given.".to_owned();
    // SAFETY: the texts end with zero and live until the call is over.
    if unsafe { ShellExecuteExW(&mut ask) } == 0 || ask.hProcess.is_null() {
        return Err(refused());
    }
    let mut code = 1;
    // SAFETY: the handle is ours and closed once.
    unsafe {
        if WaitForSingleObject(ask.hProcess, INFINITE) == WAIT_OBJECT_0 {
            GetExitCodeProcess(ask.hProcess, &mut code);
        }
        CloseHandle(ask.hProcess);
    }
    (code == 0)
        .then_some(())
        .ok_or_else(|| "Windows did not take the change.".into())
}

/// One argument of a command line, by the rules Windows programs read it with.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for letter in text.chars() {
        match letter {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(letter);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out.push('"');
    out
}

/// What the elevated program does: one switch for one entry of everyone.
pub fn approve_elevated(arguments: &[String]) -> Result<(), String> {
    let wrong = || "This change is not known.".to_owned();
    let [place, state, name] = arguments else {
        return Err(wrong());
    };
    let known = PLACES.iter().any(|p| p.everyone && p.approved == place);
    let on = match state.as_str() {
        "on" => true,
        "off" => false,
        _ => return Err(wrong()),
    };
    if !known || name.is_empty() {
        return Err(wrong());
    }
    approve(HKEY_LOCAL_MACHINE, APPROVED, place, name, on)
}

pub fn set_delay(_: &str, _: u32) -> Result<(), String> {
    Err("Windows has no delay for startup apps.".into())
}

pub fn add_command(name: &str, command: &str) -> Result<(), String> {
    // The longest command that Windows runs from there.
    if command.trim().chars().count() > 260 {
        return Err("This command is too long for Windows to start.".into());
    }
    let name = name.trim();
    reg::set_text(HKEY_CURRENT_USER, RUN, name, command.trim())?;
    // A switch left over from an app of this name would keep it off.
    approve(HKEY_CURRENT_USER, APPROVED, "Run", name, true)
}

/// The shortcuts of Start, which can be copied into the Startup folder.
pub fn startable() -> Vec<super::App> {
    let mut found = Vec::new();
    for id in [&FOLDERID_Programs, &FOLDERID_CommonPrograms] {
        if let Some(folder) = known_folder(id) {
            shortcuts(&folder, 0, &mut found);
        }
    }
    found.sort_by_key(|app| app.name.to_lowercase());
    found.dedup_by(|a, b| a.name == b.name);
    found
}

fn shortcuts(folder: &Path, depth: u8, found: &mut Vec<super::App>) {
    for file in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = file.path();
        if file.file_type().is_ok_and(|kind| kind.is_dir()) {
            if depth < 4 {
                shortcuts(&path, depth + 1, found);
            }
        } else if path
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("lnk"))
            && let Some(name) = path.file_stem()
        {
            found.push(super::App {
                id: path.to_string_lossy().into_owned(),
                name: name.to_string_lossy().into_owned(),
            });
        }
    }
}

pub fn add_startup(id: &str) -> Result<(), String> {
    let folder = known_folder(&FOLDERID_Startup).ok_or("There is no Startup folder.")?;
    let name = Path::new(id).file_name().ok_or("This app is gone.")?;
    fs::copy(id, folder.join(name))
        .map_err(|error| format!("The app could not be added: {error}"))?;
    let name = name.to_string_lossy();
    approve(HKEY_CURRENT_USER, APPROVED, "StartupFolder", &name, true)
}

pub fn remove_startup(file: &str) -> Result<(), String> {
    let (place, name) = parts(file)?;
    match place.id {
        "run" => reg::remove(HKEY_CURRENT_USER, RUN, name)?,
        "folder" => {
            let folder = known_folder(&FOLDERID_Startup).ok_or("There is no Startup folder.")?;
            // The name came from that folder, and nothing outside it goes.
            let name = Path::new(name).file_name().ok_or("This entry is gone.")?;
            fs::remove_file(folder.join(name))
                .map_err(|error| format!("The entry could not be removed: {error}"))?;
        }
        _ => return Err("This entry is for everyone and stays.".into()),
    }
    let key = format!(r"{APPROVED}\{}", place.approved);
    reg::remove(HKEY_CURRENT_USER, &key, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reg::TestKey;

    #[test]
    fn a_switch_is_stored_the_way_task_manager_reads_it() {
        let test = TestKey::new("startup");
        let now = FILETIME {
            dwLowDateTime: 7,
            dwHighDateTime: 9,
        };
        assert_eq!(approval(false, now), [3, 0, 0, 0, 7, 0, 0, 0, 9, 0, 0, 0]);
        assert_eq!(approval(true, now), [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        for wanted in [false, true] {
            approve(HKEY_CURRENT_USER, &test.0, "Run", "a", wanted).unwrap();
            let key = Key::open(HKEY_CURRENT_USER, &format!(r"{}\Run", test.0), 0).unwrap();
            assert_eq!(on(key.bytes("a").as_deref()), wanted);
        }
        assert!(on(None) && on(Some(&[6])) && !on(Some(&[3])));
    }

    #[test]
    fn the_elevated_program_takes_only_switches_of_everyone() {
        let ask = |parts: &[&str]| {
            let parts: Vec<_> = parts.iter().map(|p| (*p).to_owned()).collect();
            approve_elevated(&parts)
        };
        assert!(ask(&["..", "on", "a"]).is_err());
        assert!(ask(&["Run", "maybe", "a"]).is_err());
        assert!(ask(&["Run", "on", ""]).is_err());
        assert!(ask(&[]).is_err());
    }

    #[test]
    fn a_name_stays_one_argument() {
        assert_eq!(quoted("a b"), r#""a b""#);
        assert_eq!(quoted(r#"a" /x "b"#), r#""a\" /x \"b""#);
        assert_eq!(quoted(r"a\"), r#""a\\""#);
    }

    #[test]
    fn every_entry_of_this_computer_is_found_again() {
        for entry in startup() {
            assert!(parts(&entry.file).is_ok(), "{}", entry.file);
        }
        assert!(!startable().is_empty());
    }
}
