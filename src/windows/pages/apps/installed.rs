//! Installed apps: those with an entry under `Uninstall` in the registry, and
//! the packaged apps of the person.
use super::wide_path;
use crate::reg::{Key, wide};
use std::path::{Path, PathBuf};
use windows::{
    ApplicationModel::PackageSignatureKind, Management::Deployment::PackageManager, core::HSTRING,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_CANCELLED, FILETIME, GetLastError, SYSTEMTIME},
    Globalization::{DATE_SHORTDATE, GetDateFormatEx},
    System::{
        Com::{COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize},
        Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY, KEY_WOW64_64KEY},
        Threading::{INFINITE, WaitForSingleObject},
        Time::FileTimeToSystemTime,
    },
    UI::{
        Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
};

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// Where the entries are, and the letter that says so in an entry's name.
const PLACES: [(char, HKEY, u32); 3] = [
    ('m', HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY),
    ('o', HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY),
    ('u', HKEY_CURRENT_USER, 0),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// The app's own command for removing it.
    Uninstaller { program: String, parameters: String },
    /// The full name of a packaged app.
    Package(String),
    /// Says itself that it is not removed from a list like this.
    Other,
}

#[derive(Clone)]
pub struct Installed {
    pub name: String,
    pub detail: String,
    /// Not a file: it only tells the entries apart.
    pub path: PathBuf,
    pub source: Source,
    pub art: Option<(Vec<u8>, [usize; 2])>,
}

/// Nothing else goes with an app here, so there is nothing to ask first.
#[derive(Clone)]
pub struct Plan;

pub fn needs_plan(_: &Source) -> bool {
    false
}

pub fn plan(_: &Path) -> Result<Plan, String> {
    Ok(Plan)
}

pub fn others(_: &Plan) -> (String, String) {
    Default::default()
}

pub fn removable(source: &Source) -> bool {
    *source != Source::Other
}

pub fn note(source: &Source) -> &'static str {
    match source {
        Source::Package(_) => "This removes the app and what it saved.",
        _ => "The app's own uninstaller does this. It may ask for permission.",
    }
}

/// Ends the apartment that this file began.
struct Apartment;

impl Apartment {
    fn new(kind: i32) -> Option<Self> {
        // SAFETY: balanced by `drop`.
        (unsafe { CoInitializeEx(std::ptr::null(), kind as u32) } >= 0).then_some(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: the thread began it in `new`.
        unsafe { CoUninitialize() };
    }
}

pub fn installed(edge: u32) -> Vec<Installed> {
    let _apartment = Apartment::new(COINIT_APARTMENTTHREADED);
    let mut apps = Vec::new();
    for (place, root, view) in PLACES {
        let Some(list) = Key::open(root, UNINSTALL, view) else {
            continue;
        };
        for name in list.subkeys() {
            let path = format!(r"{UNINSTALL}\{name}");
            if let Some(key) = Key::open(root, &path, view) {
                apps.extend(entry(&key, place, &name, edge));
            }
        }
    }
    apps.extend(packages(edge).unwrap_or_else(|error| {
        shellwiz::log(&format!("Packaged apps could not be read: {error}"));
        Vec::new()
    }));
    apps.sort_by_key(|app| app.name.to_lowercase());
    // Some installers write the same entry in two places.
    apps.dedup_by(|a, b| a.name == b.name && a.detail == b.detail);
    apps
}

/// `None` for parts of other apps, for updates and for what has no name.
fn entry(key: &Key, place: char, id: &str, edge: u32) -> Option<Installed> {
    let name = key.text("DisplayName")?.trim().to_owned();
    // The values below `SystemComponent` are written by installers, and
    // Windows does not document them.
    let part = key.number("SystemComponent") == Some(1)
        || key.text("ParentKeyName").is_some()
        || key
            .text("ReleaseType")
            .is_some_and(|kind| kind.contains("Update") || kind == "Hotfix");
    if name.is_empty() || part {
        return None;
    }
    let installer = key.number("WindowsInstaller") == Some(1);
    let source = if key.number("NoRemove") == Some(1) {
        Source::Other
    } else {
        remover(id, installer, key.text("UninstallString").as_deref())
    };
    let size = key
        .number("EstimatedSize")
        .map(|kib| size(u64::from(kib) * 1024));
    let date = key.text("InstallDate").and_then(|text| {
        let (year, month, day) = written_day(&text)?;
        short_date(year, month, day)
    });
    let detail = detail([
        key.text("Publisher"),
        key.text("DisplayVersion"),
        size,
        date,
    ]);
    Some(Installed {
        name,
        detail,
        path: PathBuf::from(format!("{place}:{id}")),
        source,
        art: key.text("DisplayIcon").and_then(|icon| art(&icon, edge)),
    })
}

fn detail(parts: [Option<String>; 4]) -> String {
    let parts = parts.into_iter().flatten();
    let parts = parts.filter(|part| !part.trim().is_empty());
    parts.collect::<Vec<_>>().join("  ·  ")
}

fn size(bytes: u64) -> String {
    const MB: f64 = 1024. * 1024.;
    let mb = bytes as f64 / MB;
    if mb < 1. {
        "Under 1 MB".into()
    } else if mb < 1000. {
        format!("{mb:.0} MB")
    } else {
        format!("{:.1} GB", mb / 1024.)
    }
}

/// `YYYYMMDD`.
fn written_day(text: &str) -> Option<(u16, u16, u16)> {
    if text.len() != 8 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let part = |at: std::ops::Range<usize>| text[at].parse::<u16>().ok();
    let (year, month, day) = (part(0..4)?, part(4..6)?, part(6..8)?);
    ((1..=12).contains(&month) && (1..=31).contains(&day)).then_some((year, month, day))
}

/// The day as the person writes days.
fn short_date(year: u16, month: u16, day: u16) -> Option<String> {
    let time = SYSTEMTIME {
        wYear: year,
        wMonth: month,
        wDay: day,
        ..Default::default()
    };
    let mut text = [0_u16; 80];
    // SAFETY: the room is as long as said. No name asks for the person's own locale.
    let length = unsafe {
        GetDateFormatEx(
            std::ptr::null(),
            DATE_SHORTDATE,
            &time,
            std::ptr::null(),
            text.as_mut_ptr(),
            text.len() as i32,
            std::ptr::null(),
        )
    };
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    Some(String::from_utf16_lossy(&text[..length]))
}

/// What removes an app. A product of the Windows installer is removed by its
/// code, because its own command often opens the choice to repair it.
fn remover(id: &str, installer: bool, command: Option<&str>) -> Source {
    let code = id.len() == 38 && id.starts_with('{') && id.ends_with('}');
    if installer && code {
        return Source::Uninstaller {
            program: "msiexec.exe".into(),
            parameters: format!("/x {id}"),
        };
    }
    match command.and_then(split) {
        Some((program, parameters)) => Source::Uninstaller {
            program,
            parameters,
        },
        None => Source::Other,
    }
}

/// A command line as its program and the rest. Many installers leave out the
/// quotes around a path with spaces.
fn split(command: &str) -> Option<(String, String)> {
    let command = command.trim();
    let (program, rest) = if let Some(quoted) = command.strip_prefix('"') {
        quoted.split_once('"')?
    } else {
        let lower = command.to_ascii_lowercase();
        let end = lower
            .match_indices(".exe")
            .map(|(at, found)| at + found.len())
            .find(|&end| lower[end..].is_empty() || lower[end..].starts_with(' '));
        match end {
            Some(end) => command.split_at(end),
            None => command.split_once(' ').unwrap_or((command, "")),
        }
    };
    (!program.is_empty()).then(|| (program.to_owned(), rest.trim().to_owned()))
}

/// `DisplayIcon` is a file, and maybe the number of an icon in it.
fn icon_place(value: &str) -> (&str, i32) {
    let value = value.trim();
    let (file, index) = match value.rsplit_once(',') {
        Some((file, index)) => match index.trim().parse() {
            Ok(index) => (file, index),
            Err(_) => (value, 0),
        },
        None => (value, 0),
    };
    (file.trim().trim_matches('"'), index)
}

fn art(value: &str, edge: u32) -> Option<(Vec<u8>, [usize; 2])> {
    let (file, index) = icon_place(value);
    painted(
        crate::tasks::extract_icon_resource(Path::new(file), index)?,
        edge,
    )
}

/// The picture, at most `edge` pixels large.
fn painted(image: eframe::egui::ColorImage, edge: u32) -> Option<(Vec<u8>, [usize; 2])> {
    let [width, height] = image.size;
    let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
    let picture = image::RgbaImage::from_raw(width as u32, height as u32, bytes)?;
    let edge = edge.max(1).min(width.max(height) as u32);
    let small = image::imageops::thumbnail(&picture, edge, edge);
    let size = [small.width() as usize, small.height() as usize];
    Some((small.into_raw(), size))
}

/// The packaged apps of the person that have an entry in Start.
fn packages(edge: u32) -> windows::core::Result<Vec<Installed>> {
    let manager = PackageManager::new()?;
    let mut found = Vec::new();
    // No name asks for the person who is signed in, which needs no rights.
    for package in manager.FindPackagesByUserSecurityId(&HSTRING::new())? {
        let system = package.SignatureKind()? == PackageSignatureKind::System;
        if system || package.IsFramework()? || package.IsResourcePackage()? {
            continue;
        }
        // One broken package must not hide the rest.
        let one = || -> windows::core::Result<Option<Installed>> {
            let entries = package.GetAppListEntries()?;
            if entries.Size()? == 0 {
                return Ok(None);
            }
            let user_model = entries.GetAt(0)?.AppUserModelId()?.to_string();
            let name = package.DisplayName()?.to_string();
            if name.is_empty() {
                return Ok(None);
            }
            let full = package.Id()?.FullName()?.to_string();
            let version = package.Id()?.Version()?;
            let version = format!("{}.{}.{}", version.Major, version.Minor, version.Build);
            let date = package.InstalledDate().ok();
            let date = date.and_then(|date| day_of(date.UniversalTime));
            let publisher = package.PublisherDisplayName().ok().map(|p| p.to_string());
            let icon = crate::package_icon::path_from_id(&user_model)
                .and_then(|path| crate::package_icon::load(&path));
            Ok(Some(Installed {
                name,
                detail: detail([publisher, Some(version), None, date]),
                path: PathBuf::from(format!("p:{full}")),
                source: Source::Package(full),
                art: icon.and_then(|image| painted(image, edge)),
            }))
        };
        match one() {
            Ok(app) => found.extend(app),
            Err(error) => shellwiz::log(&format!("A packaged app could not be read: {error}")),
        }
    }
    Ok(found)
}

/// The day of a time counted in steps of 100 ns since 1601.
fn day_of(ticks: i64) -> Option<String> {
    let time = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut day = SYSTEMTIME::default();
    // SAFETY: both are of this function.
    (unsafe { FileTimeToSystemTime(&time, &mut day) } != 0)
        .then(|| short_date(day.wYear, day.wMonth, day.wDay))?
}

/// Removes an app. `Ok(false)` says that its uninstaller was opened and the
/// app is still listed, because many of them go on by themselves.
pub fn remove(path: &Path, source: &Source, _: Option<Plan>) -> Result<bool, String> {
    match source {
        Source::Package(full) => {
            let _apartment = Apartment::new(COINIT_MULTITHREADED);
            PackageManager::new()
                .and_then(|manager| manager.RemovePackageAsync(&HSTRING::from(full.as_str())))
                .and_then(|removal| removal.join())
                .map(|_| true)
                .map_err(|error| format!("Windows could not remove the app: {}", error.message()))
        }
        Source::Uninstaller {
            program,
            parameters,
        } => {
            run(program, parameters)?;
            Ok(!listed(path))
        }
        Source::Other => Err("This app cannot be removed from here.".into()),
    }
}

fn listed(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let found = text.split_once(':').and_then(|(letter, id)| {
        let (_, root, view) = PLACES.into_iter().find(|p| letter.starts_with(p.0))?;
        Key::open(root, &format!(r"{UNINSTALL}\{id}"), view)
    });
    found.is_some()
}

/// Starts the uninstaller as Windows starts programs, so that it can ask for
/// permission itself, and waits for it.
fn run(program: &str, parameters: &str) -> Result<(), String> {
    let _apartment = Apartment::new(COINIT_APARTMENTTHREADED);
    let (program, parameters) = (wide(program), wide(parameters));
    let folder = std::env::var_os("SystemRoot").map(|root| wide_path(Path::new(&root)));
    let mut ask = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpFile: program.as_ptr(),
        lpParameters: parameters.as_ptr(),
        lpDirectory: folder.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: the texts end with zero and live until the call is over.
    if unsafe { ShellExecuteExW(&mut ask) } == 0 {
        // SAFETY: nothing ran in between.
        return Err(match unsafe { GetLastError() } {
            ERROR_CANCELLED => "Nothing was removed.".into(),
            error => format!(
                "The uninstaller did not start: {}",
                std::io::Error::from_raw_os_error(error as i32)
            ),
        });
    }
    if !ask.hProcess.is_null() {
        // SAFETY: the handle is ours and closed once.
        unsafe {
            WaitForSingleObject(ask.hProcess, INFINITE);
            CloseHandle(ask.hProcess);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reg::{self, TestKey};

    #[test]
    fn a_command_is_cut_after_its_program() {
        let cut = |text| split(text).map(|(a, b)| format!("{a}|{b}"));
        assert_eq!(
            cut(r#""C:\A b\un.exe" /S"#).as_deref(),
            Some(r"C:\A b\un.exe|/S")
        );
        assert_eq!(
            cut(r"C:\A b\un.EXE /S /x").as_deref(),
            Some(r"C:\A b\un.EXE|/S /x")
        );
        assert_eq!(
            cut("MsiExec.exe /I{1}").as_deref(),
            Some("MsiExec.exe|/I{1}")
        );
        assert_eq!(
            cut(r"C:\a.exe.d\un.exe").as_deref(),
            Some(r"C:\a.exe.d\un.exe|")
        );
        assert_eq!(cut("  "), None);
    }

    #[test]
    fn an_installer_product_is_removed_by_its_code() {
        let code = "{01234567-89AB-CDEF-0123-456789ABCDEF}";
        let found = remover(code, true, Some("MsiExec.exe /I{x}"));
        let wanted = format!("/x {code}");
        assert!(matches!(found, Source::Uninstaller { parameters, .. } if parameters == wanted));
        assert_eq!(remover("name", false, None), Source::Other);
    }

    #[test]
    fn days_sizes_and_icons_are_read_as_written() {
        assert_eq!(written_day("20260301"), Some((2026, 3, 1)));
        assert_eq!(written_day("20261301"), None);
        assert_eq!(written_day("3/1/2026"), None);
        assert_eq!(size(10), "Under 1 MB");
        assert_eq!(size(300 * 1024 * 1024), "300 MB");
        assert_eq!(size(3 * 1024 * 1024 * 1024), "3.0 GB");
        assert_eq!(icon_place(r#""C:\a b.exe",-3"#), (r"C:\a b.exe", -3));
        assert_eq!(icon_place(r"C:\a,b.ico"), (r"C:\a,b.ico", 0));
        assert!(short_date(2026, 3, 1).is_some_and(|text| text.contains("26")));
    }

    #[test]
    fn an_entry_of_the_test_is_read_and_parts_of_apps_are_left_out() {
        let test = TestKey::new("installed");
        let root = HKEY_CURRENT_USER;
        reg::set_text(root, &test.0, "DisplayName", "Test app").unwrap();
        reg::set_text(root, &test.0, "Publisher", "Maker").unwrap();
        reg::set_text(root, &test.0, "UninstallString", r"C:\x\un.exe /S").unwrap();
        let read = || {
            let key = Key::open(root, &test.0, 0).unwrap();
            entry(&key, 'u', "Test app", 24)
        };
        let app = read().unwrap();
        assert_eq!(
            (app.name.as_str(), app.detail.as_str()),
            ("Test app", "Maker")
        );
        assert!(removable(&app.source));
        let dword = windows_sys::Win32::System::Registry::REG_DWORD;
        reg::set(
            root,
            &test.0,
            "SystemComponent",
            dword,
            &1_u32.to_le_bytes(),
        )
        .unwrap();
        assert!(read().is_none());
    }

    #[test]
    fn the_apps_of_this_computer_are_found() {
        let apps = installed(24);
        assert!(apps.len() > 5, "{}", apps.len());
        assert!(apps.iter().all(|app| !app.name.is_empty()));
        assert!(apps.iter().any(|app| app.art.is_some()));
    }
}
