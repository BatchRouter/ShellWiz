use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Read;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

pub use crate::entry::{Entry, Kind};
use serde::Deserialize;
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_CANCELLED, ERROR_ELEVATION_REQUIRED, ERROR_FILE_NOT_FOUND,
    ERROR_NO_ASSOCIATION, ERROR_PATH_NOT_FOUND, GetLastError, RPC_E_CHANGED_MODE,
};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::UI::Shell::Common::ITEMIDLIST;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads,
    FOLDERID_LocalAppData, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Profile, FOLDERID_Programs,
    FOLDERID_System, FOLDERID_Videos, FOLDERID_Windows, SEE_MASK_FLAG_NO_UI, SEE_MASK_IDLIST,
    SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHGetKnownFolderPath, SHParseDisplayName, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_sys::core::GUID;

const SEARCH_LIMIT: usize = 12;
const SEARCH_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_SEARCH_OUTPUT: u64 = 2 * 1024 * 1024;
const TOOL_MANIFEST: &str = ".shellwiz-tool.json";
const MAX_MANIFEST_BYTES: u64 = 16 * 1024;
const SEARCHWIZ_TOOL: &str = "searchwiz";
const SEARCHWIZ_EXE: &str = "searchwiz.exe";
struct DesktopTool {
    id: &'static str,
    name: &'static str,
    executables: &'static [&'static str],
    desktop_since: [u64; 3],
    desktop_subcommands: &'static [&'static str],
}

impl DesktopTool {
    const fn new(
        id: &'static str,
        name: &'static str,
        executables: &'static [&'static str],
        desktop_since: [u64; 3],
    ) -> Self {
        Self {
            id,
            name,
            executables,
            desktop_since,
            desktop_subcommands: &[],
        }
    }

    const fn with_desktop_subcommands(mut self, names: &'static [&'static str]) -> Self {
        self.desktop_subcommands = names;
        self
    }
}

const DESKTOP_TOOLS: &[DesktopTool] = &[
    DesktopTool::new("apiwiz", "ApiWiz", &["awz.exe", "apiwiz.exe"], [0, 0, 0])
        .with_desktop_subcommands(&["awz.exe"]),
    DesktopTool::new("benchwiz", "BenchWiz", &["bwiz.exe"], [0, 2, 0])
        .with_desktop_subcommands(&["bwiz.exe"]),
    DesktopTool::new("copywiz", "CopyWiz", &["copywiz-desktop.exe"], [0, 5, 0]),
    DesktopTool::new("diskwiz", "DiskWiz", &["dwz.exe", "diskwiz.exe"], [0, 0, 0])
        .with_desktop_subcommands(&["dwz.exe"]),
    DesktopTool::new("grepwiz", "GrepWiz", &["gwz.exe"], [0, 2, 0])
        .with_desktop_subcommands(&["gwz.exe"]),
    DesktopTool::new("hashwiz", "HashWiz", &["hwz.exe"], [0, 2, 0])
        .with_desktop_subcommands(&["hwz.exe"]),
    DesktopTool::new("mcpwiz", "McpWiz", &["mwz.exe"], [0, 3, 0])
        .with_desktop_subcommands(&["mwz.exe"]),
    DesktopTool::new(SEARCHWIZ_TOOL, "SearchWiz", &[SEARCHWIZ_EXE], [0, 0, 0]),
    DesktopTool::new("spacewiz", "SpaceWiz", &["spacewiz.exe"], [0, 0, 0]),
    DesktopTool::new("taskwiz", "TaskWiz", &["twz.exe", "taskwiz.exe"], [0, 1, 0])
        .with_desktop_subcommands(&["twz.exe", "taskwiz.exe"]),
    DesktopTool::new("watchwiz", "WatchWiz", &["wwz.exe"], [0, 2, 0])
        .with_desktop_subcommands(&["wwz.exe"]),
    DesktopTool::new("zipwiz", "ZipWiz", &["zipwiz-desktop.exe"], [0, 0, 0]),
];

/// The desktop executable candidates for this release, in preference order.
pub fn desktop_executables(id: &str, tag: &str) -> &'static [&'static str] {
    let Some(version) = managed_version(tag) else {
        return &[];
    };
    DESKTOP_TOOLS
        .iter()
        .find(|tool| tool.id == id && version >= tool.desktop_since)
        .map_or(&[], |tool| tool.executables)
}

fn desktop_arguments(path: &Path) -> &'static [&'static str] {
    if path.file_name().is_some_and(|name| {
        DESKTOP_TOOLS
            .iter()
            .flat_map(|tool| tool.desktop_subcommands)
            .any(|executable| name.eq_ignore_ascii_case(executable))
    }) {
        &["desktop"]
    } else {
        &[]
    }
}

/// Prepare the product's desktop invocation without starting a process.
pub fn desktop_command(path: &Path) -> Command {
    let mut command = Command::new(path);
    let arguments = desktop_arguments(path);
    if !arguments.is_empty() {
        command.args(arguments).creation_flags(CREATE_NO_WINDOW);
    }
    command
}

pub fn apps() -> Vec<Entry> {
    let mut entries = BTreeMap::new();
    if let Some(local) = known_folder(&FOLDERID_LocalAppData) {
        let programs = local.join("Programs");
        if let Some(root) = managed_tools_root(&programs) {
            for app in DESKTOP_TOOLS {
                if let Some(tool) = latest_managed_app(&root, app.id) {
                    add_app(&mut entries, app.name.to_owned(), tool.launch_path);
                }
            }
        }
        for app in DESKTOP_TOOLS {
            for executable in app.executables {
                for base in [&programs, &local] {
                    add_executable(&mut entries, app.name, base.join(app.name).join(executable));
                }
            }
        }
        for (label, binary) in [
            ("FindWiz", "FindWiz/findwiz.exe"),
            ("FindWiz", "SearchWiz/findwiz.exe"),
        ] {
            add_executable(&mut entries, label, programs.join(binary));
        }
        add_executable(
            &mut entries,
            "Windows Terminal",
            local.join("Microsoft/WindowsApps/wt.exe"),
        );
    }
    if let Ok(executable) = std::env::current_exe() {
        add_executable(
            &mut entries,
            "KeyWiz",
            executable.with_file_name("KeyWiz.exe"),
        );
    }

    if let Some(windows) = known_folder(&FOLDERID_Windows) {
        add_executable(&mut entries, "File Explorer", windows.join("explorer.exe"));
    }
    if let Some(system) = known_folder(&FOLDERID_System) {
        add_executable(&mut entries, "Notepad", system.join("notepad.exe"));
    }
    if let Some(manager) = native_task_manager() {
        add_app(&mut entries, manager.label, manager.path);
    }

    for folder in [&FOLDERID_Programs, &FOLDERID_CommonPrograms] {
        if let Some(root) = known_folder(folder) {
            for path in shortcuts(&root) {
                if let Some(stem) = path.file_stem() {
                    let label = stem.to_string_lossy().into_owned();
                    if !is_uninstaller(&label) {
                        add_app(&mut entries, label, path);
                    }
                }
            }
        }
    }

    // AppsFolder includes packaged applications missing from the filesystem menus.
    // Keep actual shortcuts and direct executables as the preferred launch paths.
    for (name, path) in packaged_apps() {
        if !is_uninstaller(&name) {
            add_app(&mut entries, name, path)
        }
    }
    entries.into_values().collect()
}

pub fn task_manager(apps: &[Entry]) -> Option<&Entry> {
    ["TaskWiz", "Task Manager"].into_iter().find_map(|name| {
        apps.iter()
            .find(|entry| entry.kind == Kind::App && entry.label.eq_ignore_ascii_case(name))
    })
}

fn native_task_manager() -> Option<Entry> {
    let path = known_folder(&FOLDERID_System)?.join("Taskmgr.exe");
    path.is_file().then(|| Entry {
        label: "Task Manager".into(),
        path,
        kind: Kind::App,
    })
}

pub fn places() -> Vec<Entry> {
    [
        ("Home", &FOLDERID_Profile),
        ("Desktop", &FOLDERID_Desktop),
        ("Documents", &FOLDERID_Documents),
        ("Downloads", &FOLDERID_Downloads),
        ("Pictures", &FOLDERID_Pictures),
        ("Music", &FOLDERID_Music),
        ("Videos", &FOLDERID_Videos),
    ]
    .into_iter()
    .filter_map(|(label, id)| {
        let path = known_folder(id).filter(|path| path.is_dir())?;
        Some(Entry {
            label: label.to_owned(),
            path,
            kind: Kind::Folder,
        })
    })
    .collect()
}

pub fn launch(entry: &Entry) -> Result<(), String> {
    launch_entry(entry).or_else(|error| {
        if entry.kind == Kind::App
            && entry.label.eq_ignore_ascii_case("TaskWiz")
            && let Some(manager) = native_task_manager()
        {
            return launch_entry(&manager);
        }
        Err(error)
    })
}

/// Only known apps start without the shell. A file found by search can be a
/// download, and Windows checks those only when the shell opens them.
fn starts_directly(entry: &Entry) -> bool {
    entry.kind == Kind::App
        && entry.path.is_absolute()
        && entry
            .path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}

/// One shell item, named exactly. Given a path, Windows Shell can prefer a program, so opening
/// `Report` could run `Report.exe` beside it. An ID list names only an item that exists.
struct ShellItem(*mut ITEMIDLIST);

impl ShellItem {
    /// COM must be initialized. The error is a Windows error code.
    fn new(path: &Path) -> Result<Self, u32> {
        let path: Vec<u16> = shell_path(path)
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        let mut item = null_mut();
        let status =
            unsafe { SHParseDisplayName(path.as_ptr(), null_mut(), &mut item, 0, null_mut()) };
        let item = Self(item);
        if status < 0 || item.0.is_null() {
            let status = status as u32;
            // 0x8007xxxx carries a plain Windows error.
            return Err(if status >> 16 == 0x8007 {
                status & 0xFFFF
            } else {
                status
            });
        }
        Ok(item)
    }
}

impl Drop for ShellItem {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(self.0.cast()) };
    }
}

/// The shell parser does not take `/`, `..` or the `\\?\` prefix.
fn shell_path(path: &Path) -> PathBuf {
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let mut parts = path.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return path;
    };
    let mut plain = std::ffi::OsString::new();
    match prefix.kind() {
        Prefix::VerbatimDisk(drive) => plain.push(format!("{}:", char::from(drive))),
        Prefix::VerbatimUNC(server, share) => {
            plain.push(r"\\");
            plain.push(server);
            plain.push(r"\");
            plain.push(share);
        }
        _ => return path,
    }
    plain.push(parts.as_path());
    plain.into()
}

/// COM must be initialized. The error is a Windows error code.
/// `verb` is what the menu of the item calls it.
fn open_item(path: &Path, verb: *const u16, parameters: *const u16) -> Result<(), u32> {
    let item = ShellItem::new(path)?;
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // The calling thread can end right after this, and the app shows errors itself.
        fMask: SEE_MASK_IDLIST | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb,
        lpParameters: parameters,
        nShow: SW_SHOWNORMAL,
        lpIDList: item.0.cast(),
        ..Default::default()
    };
    if unsafe { ShellExecuteExW(&mut info) } != 0 {
        return Ok(());
    }
    match unsafe { GetLastError() } {
        // The user chose Cancel in a Windows prompt.
        ERROR_CANCELLED => Ok(()),
        code => Err(code),
    }
}

/// Apps from the store and files have no such choice.
pub fn can_open_as_admin(entry: &Entry) -> bool {
    let program = |kind: &std::ffi::OsStr| {
        kind.eq_ignore_ascii_case("exe") || kind.eq_ignore_ascii_case("lnk")
    };
    entry.kind == Kind::App
        && package_id(entry).is_none()
        && entry.path.is_absolute()
        && entry.path.extension().is_some_and(program)
}

/// Windows asks the person before it starts.
pub fn launch_as_admin(entry: &Entry) -> Result<(), String> {
    start(entry, true)
}

fn launch_entry(entry: &Entry) -> Result<(), String> {
    start(entry, false)
}

fn start(entry: &Entry, admin: bool) -> Result<(), String> {
    if !valid_path(entry) || entry.path.as_os_str().encode_wide().any(|unit| unit == 0) {
        return Err("The selected item has an invalid path.".into());
    }
    let arguments = if entry.kind == Kind::App {
        desktop_arguments(&entry.path)
    } else {
        &[]
    };
    if !admin && starts_directly(entry) {
        match desktop_command(&entry.path).spawn() {
            Ok(_) => return Ok(()),
            Err(error) if error.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED as i32) => {}
            Err(error) => {
                return Err(format!(
                    "Windows could not start the selected app ({error})."
                ));
            }
        }
    }

    // ShellExecute can delegate to COM shell extensions.
    let initialized = unsafe {
        CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        )
    };
    if initialized < 0 && initialized != RPC_E_CHANGED_MODE {
        return Err(format!(
            "Windows could not initialize the shell (0x{initialized:08X})."
        ));
    }

    // Ask Windows to activate AppsFolder entries directly. This path does not
    // require a running Explorer desktop on the current window station.
    if let Some(id) = package_id(entry) {
        let result = activate_package(id);
        if initialized >= 0 {
            unsafe { CoUninitialize() };
        }
        return result
            .map_err(|error| format!("Windows could not activate the selected app ({error})."));
    }
    let parameters = if arguments.is_empty() {
        null()
    } else {
        windows_sys::core::w!("desktop")
    };
    let verb = if admin {
        windows_sys::core::w!("runas")
    } else {
        windows_sys::core::w!("open")
    };
    let result = open_item(&entry.path, verb, parameters);
    if initialized >= 0 {
        unsafe { CoUninitialize() };
    }
    match result {
        Ok(()) => Ok(()),
        Err(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => {
            Err("Windows could not find the selected item.".into())
        }
        Err(ERROR_ACCESS_DENIED) => Err("Windows denied access to the selected item.".into()),
        Err(ERROR_NO_ASSOCIATION) => {
            Err("Windows has no default app for the selected item.".into())
        }
        Err(code) => Err(format!(
            "Windows could not open the selected item (0x{code:08X})."
        )),
    }
}

pub fn file_search_available() -> bool {
    searchwiz_cli().is_some()
}

pub fn search_files(query: &str, superseded: impl Fn() -> bool) -> Result<Vec<Entry>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let cli = searchwiz_cli().ok_or("SearchWiz is not installed.")?;
    let limit = SEARCH_LIMIT.to_string();
    let output = search_output(
        &cli,
        ["--json", "search", "--limit", &limit, "--", query],
        superseded,
    )?;
    parse_search_results(&output)
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    let mut path = null_mut();
    let result = unsafe { SHGetKnownFolderPath(id, 0, null_mut(), &mut path) };
    if path.is_null() {
        return None;
    }

    // On success the shell provides a null-terminated string owned by the caller.
    let folder = (result >= 0).then(|| unsafe {
        let mut length = 0;
        while *path.add(length) != 0 {
            length += 1;
        }
        PathBuf::from(std::ffi::OsString::from_wide(std::slice::from_raw_parts(
            path, length,
        )))
    });
    unsafe { CoTaskMemFree(path.cast()) };
    folder
}

fn add_executable(entries: &mut BTreeMap<String, Entry>, label: &str, path: PathBuf) {
    if path.is_file() {
        add_app(entries, label.to_owned(), path);
    }
}

fn add_app(entries: &mut BTreeMap<String, Entry>, label: String, path: PathBuf) {
    entries.entry(label.to_lowercase()).or_insert(Entry {
        label,
        path,
        kind: Kind::App,
    });
}

fn is_uninstaller(label: &str) -> bool {
    let label = label.to_ascii_lowercase();
    label
        .split(|character: char| !character.is_alphanumeric())
        .any(|word| {
            matches!(word, "uninstall" | "uninstaller")
                || word.strip_prefix("unins").is_some_and(|suffix| {
                    !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
                })
        })
}

fn shortcuts(root: &Path) -> Vec<PathBuf> {
    let mut directories = vec![root.to_path_buf()];
    let mut results = Vec::new();
    while let Some(directory) = directories.pop() {
        let Ok(children) = fs::read_dir(directory) else {
            continue;
        };
        for child in children.flatten() {
            let Ok(file_type) = child.file_type() else {
                continue;
            };
            if file_type.is_dir() {
                if child.metadata().is_ok_and(|metadata| {
                    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
                }) {
                    directories.push(child.path());
                }
            } else if file_type.is_file() {
                let path = child.path();
                if path.extension().is_some_and(|ext| {
                    ["lnk", "url", "appref-ms"]
                        .iter()
                        .any(|supported| ext.eq_ignore_ascii_case(supported))
                }) {
                    results.push(path);
                }
            }
        }
    }
    results.sort_unstable();
    results
}

fn searchwiz_cli() -> Option<PathBuf> {
    let programs = known_folder(&FOLDERID_LocalAppData)?.join("Programs");
    if let Some(cli) = managed_searchwiz_cli(&programs) {
        return Some(cli);
    }
    let cli = programs.join("SearchWiz/srw.exe");
    cli.is_file().then_some(cli)
}

fn managed_searchwiz_cli(programs: &Path) -> Option<PathBuf> {
    if let Some(root) = managed_tools_root(programs)
        && let Some(tool) = latest_managed_app(&root, SEARCHWIZ_TOOL)
    {
        let bundled = tool.launch_path.with_file_name("srw.exe");
        if ordinary_entry(&bundled, false) {
            return Some(bundled);
        }
        let at_root = tool.directory.join("srw.exe");
        if ordinary_entry(&at_root, false) {
            return Some(at_root);
        }
    }
    None
}

#[derive(Deserialize)]
struct ToolManifest {
    tool_id: String,
    release_tag: String,
    asset_sha256: String,
    launch_path: Option<PathBuf>,
}

struct ManagedApp {
    directory: PathBuf,
    launch_path: PathBuf,
}

fn managed_tools_root(programs: &Path) -> Option<PathBuf> {
    let shellwiz = programs.join("ShellWiz");
    let tools = shellwiz.join("Tools");
    let safe = [programs, shellwiz.as_path(), tools.as_path()]
        .into_iter()
        .all(|path| ordinary_entry(path, true));
    safe.then_some(tools)
}

fn latest_managed_app(root: &Path, id: &str) -> Option<ManagedApp> {
    let product = root.join(id);
    if !ordinary_entry(&product, true) {
        return None;
    }
    fs::read_dir(product)
        .ok()?
        .flatten()
        .filter_map(|directory| {
            let folder_name = directory.file_name();
            let tag = folder_name.to_str()?;
            let version = managed_version(tag)?;
            let directory = directory.path();
            if !ordinary_entry(&directory, true) {
                return None;
            }
            let manifest_path = directory.join(TOOL_MANIFEST);
            if !ordinary_entry(&manifest_path, false) {
                return None;
            }
            let mut json = Vec::new();
            fs::File::open(manifest_path)
                .ok()?
                .take(MAX_MANIFEST_BYTES + 1)
                .read_to_end(&mut json)
                .ok()?;
            if json.len() as u64 > MAX_MANIFEST_BYTES {
                return None;
            }
            let manifest: ToolManifest = serde_json::from_slice(&json).ok()?;
            if manifest.tool_id != id
                || manifest.release_tag != tag
                || manifest.asset_sha256.len() != 64
                || !manifest
                    .asset_sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit())
            {
                return None;
            }
            let relative = manifest.launch_path?;
            let filename = relative.file_name()?;
            if !desktop_executables(id, tag)
                .iter()
                .any(|executable| filename.eq_ignore_ascii_case(executable))
            {
                return None;
            }
            let launch_path = managed_executable(&directory, &relative)?;
            Some((
                version,
                ManagedApp {
                    directory,
                    launch_path,
                },
            ))
        })
        .max_by(|(left_version, left), (right_version, right)| {
            left_version
                .cmp(right_version)
                .then_with(|| left.directory.cmp(&right.directory))
        })
        .map(|(_, tool)| tool)
}

fn managed_version(tag: &str) -> Option<[u64; 3]> {
    if tag.len() > 32 {
        return None;
    }
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut numbers = [0; 3];
    for number in &mut numbers {
        let part = parts.next()?;
        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        *number = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

fn managed_executable(directory: &Path, relative: &Path) -> Option<PathBuf> {
    let mut current = directory.to_path_buf();
    let mut parts = relative.to_str()?.split(['/', '\\']).peekable();
    while let Some(part) = parts.next() {
        if part.is_empty()
            || part.ends_with(['.', ' '])
            || part
                .chars()
                .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        {
            return None;
        }
        current.push(part);
        if !ordinary_entry(&current, parts.peek().is_some()) {
            return None;
        }
    }
    Some(current)
}

fn ordinary_entry(path: &Path, directory: bool) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| {
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && if directory {
                metadata.is_dir()
            } else {
                metadata.is_file()
            }
    })
}

fn search_output(
    cli: &Path,
    args: [&str; 6],
    superseded: impl Fn() -> bool,
) -> Result<Vec<u8>, String> {
    let mut child = Command::new(cli)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Could not start SearchWiz ({error})."))?;
    let deadline = Instant::now() + SEARCH_TIMEOUT;
    let stdout = child.stdout.take().expect("SearchWiz stdout is piped");
    let (writer, reader) = mpsc::sync_channel(1);
    if thread::Builder::new()
        .spawn(move || {
            let mut output = Vec::new();
            let result = stdout
                .take(MAX_SEARCH_OUTPUT + 1)
                .read_to_end(&mut output)
                .map(|_| output);
            let _ = writer.send(result);
        })
        .is_err()
    {
        let _ = child.kill();
        return Err("Could not read SearchWiz output.".into());
    }

    loop {
        if superseded() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Search superseded".into());
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) => return Err("SearchWiz could not search its index.".into()),
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            wait => {
                let _ = child.kill();
                return Err(match wait {
                    Ok(_) => "SearchWiz timed out.".into(),
                    Err(error) => format!("Could not wait for SearchWiz ({error})."),
                });
            }
        }
    }

    let output = reader
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .map_err(|_| "SearchWiz output did not arrive in time.")?
        .map_err(|_| "Could not read SearchWiz output.")?;
    if output.len() as u64 > MAX_SEARCH_OUTPUT {
        return Err("SearchWiz returned too much data.".into());
    }
    Ok(output)
}

#[derive(Deserialize)]
struct SearchResponse {
    results: Vec<SearchResult>,
}

#[derive(Deserialize)]
struct SearchResult {
    kind: String,
    path: PathBuf,
    path_utf16: Option<Vec<u16>>,
}

fn parse_search_results(output: &[u8]) -> Result<Vec<Entry>, String> {
    let response: SearchResponse =
        serde_json::from_slice(output).map_err(|_| "SearchWiz returned invalid search results.")?;
    let mut seen = HashSet::new();
    Ok(response
        .results
        .into_iter()
        .filter_map(|hit| {
            let path = match hit.path_utf16 {
                Some(units) => PathBuf::from(std::ffi::OsString::from_wide(&units)),
                None => hit.path,
            };
            let kind = match hit.kind.as_str() {
                "directory" => Kind::Folder,
                "file" => Kind::File,
                _ => return None,
            };
            if !path.is_absolute()
                || path.as_os_str().encode_wide().any(|unit| unit == 0)
                || !seen.insert(path.clone())
            {
                return None;
            }
            Some(Entry {
                label: path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned(),
                path,
                kind,
            })
        })
        .take(SEARCH_LIMIT)
        .collect())
}

fn activate_package(id: &str) -> windows::core::Result<()> {
    use windows::Win32::{
        System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance},
        UI::Shell::{AO_NONE, ApplicationActivationManager, IApplicationActivationManager},
    };
    use windows::core::{HSTRING, PCWSTR};
    let manager: IApplicationActivationManager =
        unsafe { CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)? };
    unsafe {
        manager.ActivateApplication(&HSTRING::from(id), PCWSTR::null(), AO_NONE)?;
    }
    Ok(())
}

pub fn valid_path(entry: &Entry) -> bool {
    entry.path.is_absolute() || package_id(entry).is_some()
}
fn package_id(entry: &Entry) -> Option<&str> {
    if entry.kind != Kind::App {
        return None;
    }
    entry
        .path
        .to_str()?
        .strip_prefix("shell:AppsFolder\\")
        .filter(|id| valid_id(id))
}
fn valid_id(id: &str) -> bool {
    let Some((family, app)) = id.split_once('!') else {
        return false;
    };
    id.len() <= 256
        && [family, app].iter().all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
}
fn packaged_apps() -> Vec<(String, PathBuf)> {
    use windows::Win32::UI::Shell::{
        BHID_EnumItems, IEnumShellItems, IShellItem, SHCreateItemFromParsingName, SIGDN,
        SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
    };
    fn name(item: &IShellItem, display: SIGDN) -> Option<String> {
        unsafe {
            let buffer = item.GetDisplayName(display).ok()?;
            let text = buffer.to_string().ok();
            CoTaskMemFree(buffer.0.cast());
            text
        }
    }
    fn items() -> windows::core::Result<Vec<(String, PathBuf)>> {
        let folder: IShellItem =
            unsafe { SHCreateItemFromParsingName(windows::core::w!("shell:AppsFolder"), None)? };
        let items: IEnumShellItems = unsafe { folder.BindToHandler(None, &BHID_EnumItems)? };
        let mut results = Vec::new();
        for _ in 0..4096 {
            let mut slot = [None];
            unsafe { items.Next(&mut slot, None)? };
            let Some(item) = slot[0].take() else { break };
            let Some(id) = name(&item, SIGDN_PARENTRELATIVEPARSING).filter(|s| valid_id(s)) else {
                continue;
            };
            if let Some(label) = name(&item, SIGDN_NORMALDISPLAY).filter(|s| !s.trim().is_empty()) {
                results.push((label, format!("shell:AppsFolder\\{id}").into()));
            }
        }
        Ok(results)
    }
    let init = unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
    if init < 0 {
        return vec![];
    }
    let list = items().unwrap_or_default();
    unsafe { CoUninitialize() };
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Shell::SHGetPathFromIDListW;

    struct ManagedFixture(PathBuf);

    impl ManagedFixture {
        fn new() -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir()
                .join(format!("shellwiz-manifest-{}-{stamp}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn write(&self, id: &str, version: &str, relative: &str, hash: &str) -> PathBuf {
            let directory = self.0.join("ShellWiz/Tools").join(id).join(version);
            fs::create_dir_all(&directory).unwrap();
            let manifest = serde_json::json!({
                "tool_id": id, "release_tag": version, "asset_sha256": hash, "launch_path": relative,
            });
            fs::write(directory.join(TOOL_MANIFEST), manifest.to_string()).unwrap();
            directory
        }
    }

    impl Drop for ManagedFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn installed_catalog_chooses_latest_valid_numeric_release() {
        let fixture = ManagedFixture::new();
        let digest = "a".repeat(64);
        let old = fixture.write("diskwiz", "v1.9.0", "diskwiz.exe", &digest);
        let newer = fixture.write("diskwiz", "v1.10.0", "bundle/dwz.exe", &digest);
        let malformed = fixture.write("diskwiz", "v9.0.0", "diskwiz.exe", "invalid");
        let escape = fixture.write("diskwiz", "v9.1.0", "../diskwiz.exe", &digest);
        fs::write(old.join("diskwiz.exe"), b"fixture").unwrap();
        let expected = newer.join("bundle/dwz.exe");
        fs::create_dir_all(expected.parent().unwrap()).unwrap();
        fs::write(&expected, b"fixture").unwrap();
        fs::write(malformed.join("diskwiz.exe"), b"fixture").unwrap();
        fs::write(escape.parent().unwrap().join("diskwiz.exe"), b"fixture").unwrap();

        let root = managed_tools_root(&fixture.0).unwrap();
        let app = latest_managed_app(&root, "diskwiz").unwrap();
        assert_eq!(app.launch_path, expected);
    }

    #[test]
    fn desktop_commands_keep_each_tools_launch_contract() {
        for (id, tag, executable) in [
            ("apiwiz", "v0.2.0", "awz.exe"),
            ("benchwiz", "v0.2.0", "bwiz.exe"),
            ("diskwiz", "v0.2.0", "dwz.exe"),
            ("grepwiz", "v0.2.0", "gwz.exe"),
            ("hashwiz", "v0.2.0", "hwz.exe"),
            ("mcpwiz", "v0.3.0", "mwz.exe"),
            ("taskwiz", "v0.1.0", "twz.exe"),
            ("watchwiz", "v0.2.0", "wwz.exe"),
        ] {
            assert_eq!(desktop_executables(id, tag).first(), Some(&executable));
            let command = desktop_command(Path::new(executable));
            assert!(command.get_args().eq(["desktop"]));
        }
        assert_eq!(
            desktop_executables("copywiz", "v0.5.0"),
            &["copywiz-desktop.exe"]
        );
        assert!(desktop_executables("copywiz", "v0.4.1").is_empty());
        assert!(desktop_executables("mcpwiz", "v0.2.1").is_empty());
        assert_eq!(
            desktop_executables("taskwiz", "v0.1.0"),
            &["twz.exe", "taskwiz.exe"]
        );
        assert!(desktop_executables("taskwiz", "v0.0.9").is_empty());
        assert!(
            desktop_command(Path::new("TaskWiz.EXE"))
                .get_args()
                .eq(["desktop"])
        );
        for executable in [
            "apiwiz.exe",
            "diskwiz.exe",
            "copywiz-desktop.exe",
            "FileWiz.exe",
            "KeyWiz.exe",
        ] {
            assert_eq!(desktop_command(Path::new(executable)).get_args().len(), 0);
        }
    }

    #[test]
    fn managed_taskwiz_is_preferred_and_missing_install_falls_back() {
        let fixture = ManagedFixture::new();
        let directory = fixture.write("taskwiz", "v0.1.0", "twz.exe", &"c".repeat(64));
        let executable = directory.join("twz.exe");
        fs::write(&executable, b"fixture").unwrap();
        let root = managed_tools_root(&fixture.0).unwrap();
        let native = Entry {
            label: "Task Manager".into(),
            path: r"C:\Windows\System32\Taskmgr.exe".into(),
            kind: Kind::App,
        };
        let choose_manager = || {
            let mut apps = vec![native.clone()];
            if let Some(tool) = latest_managed_app(&root, "taskwiz") {
                apps.push(Entry {
                    label: "TaskWiz".into(),
                    path: tool.launch_path,
                    kind: Kind::App,
                });
            }
            task_manager(&apps).unwrap().path.clone()
        };
        assert_eq!(choose_manager(), executable);
        fs::remove_file(executable).unwrap();
        assert_eq!(choose_manager(), native.path);
    }

    #[test]
    fn searchwiz_cli_must_come_from_the_selected_valid_desktop_install() {
        let fixture = ManagedFixture::new();
        let digest = "b".repeat(64);
        let old = fixture.write(SEARCHWIZ_TOOL, "v1.0.0", SEARCHWIZ_EXE, &digest);
        let newer = fixture.write(SEARCHWIZ_TOOL, "v2.0.0", SEARCHWIZ_EXE, &digest);
        for directory in [&old, &newer] {
            fs::write(directory.join(SEARCHWIZ_EXE), b"fixture").unwrap();
        }
        fs::write(old.join("srw.exe"), b"fixture").unwrap();
        assert!(managed_searchwiz_cli(&fixture.0).is_none());
        let cli = newer.join("srw.exe");
        fs::write(&cli, b"fixture").unwrap();
        assert_eq!(managed_searchwiz_cli(&fixture.0), Some(cli));
    }

    #[test]
    fn executables_found_as_files_open_through_the_shell() {
        let mut entry = Entry {
            label: "Example.EXE".into(),
            kind: Kind::App,
            path: r"C:\Downloads\Example.EXE".into(),
        };
        assert!(starts_directly(&entry));
        entry.kind = Kind::File;
        assert!(!starts_directly(&entry));
        entry.kind = Kind::Folder;
        assert!(!starts_directly(&entry));
        entry.kind = Kind::App;
        entry.path = r"C:\Menu\Example.lnk".into();
        assert!(!starts_directly(&entry));
    }

    fn item_path(path: &Path) -> std::ffi::OsString {
        let item = ShellItem::new(path).unwrap();
        let mut buffer = [0; 260];
        assert_ne!(
            unsafe { SHGetPathFromIDListW(item.0, buffer.as_mut_ptr()) },
            0
        );
        let length = buffer.iter().position(|&unit| unit == 0).unwrap();
        std::ffi::OsString::from_wide(&buffer[..length])
    }

    #[test]
    fn shell_items_name_the_exact_file_or_folder() {
        let fixture = ManagedFixture::new();
        // The temporary folder can have a short name, which the shell expands.
        let root = fs::canonicalize(&fixture.0).unwrap();
        fs::create_dir(root.join("Report")).unwrap();
        for name in ["Report.exe", "README", "README.exe", "Gone.exe"] {
            fs::write(root.join(name), b"fixture").unwrap();
        }
        unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
        let items = ["Report", "Report.exe", "README", "README.exe"].map(|name| {
            let path = root.join(name);
            (item_path(&path), shell_path(&path))
        });
        let missing = ShellItem::new(&root.join("Gone")).is_err();
        unsafe { CoUninitialize() };
        for (item, path) in items {
            assert_eq!(item, path.as_os_str());
        }
        assert!(missing);
    }

    #[test]
    fn shell_paths_are_plain_windows_paths() {
        for (path, plain) in [
            (r"C:\Files\README", r"C:\Files\README"),
            ("C:/Files/./Old/../README", r"C:\Files\README"),
            (r"\\?\C:\Files\README", r"C:\Files\README"),
            (r"\\?\C:\", r"C:\"),
            (r"\\server\share\README", r"\\server\share\README"),
            (r"\\?\UNC\server\share\README", r"\\server\share\README"),
        ] {
            assert_eq!(shell_path(Path::new(path)).as_os_str(), plain);
        }
    }

    #[test]
    fn only_app_entries_can_request_activation_with_a_valid_package_id() {
        let mut entry = Entry {
            label: "Example".into(),
            kind: Kind::App,
            path: r"shell:AppsFolder\Example.Test_123!App".into(),
        };
        assert_eq!(package_id(&entry), Some("Example.Test_123!App"));
        assert!(valid_path(&entry));
        entry.kind = Kind::File;
        assert!(!valid_path(&entry));
        for id in [
            "!App",
            "Company!",
            "Company!App!Other",
            "Company!App/Other",
            "Company!App x",
        ] {
            assert!(!valid_id(id));
        }
    }

    #[test]
    fn app_labels_are_sorted_and_ascii_case_duplicates_keep_the_first_entry() {
        let mut apps = BTreeMap::new();
        let executable = PathBuf::from(r"C:\Programs\SpaceWiz\spacewiz.exe");
        add_app(&mut apps, "SpaceWiz".into(), executable.clone());
        add_app(
            &mut apps,
            "Alpha".into(),
            PathBuf::from(r"C:\Menu\Alpha.lnk"),
        );
        add_app(
            &mut apps,
            "spacewiz".into(),
            PathBuf::from(r"C:\Menu\SpaceWiz.lnk"),
        );

        let entries: Vec<_> = apps.into_values().collect();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].label, "Alpha");
        assert_eq!(entries[1].path, executable);
    }

    #[test]
    fn shortcuts_for_uninstallers_are_excluded() {
        assert!(is_uninstaller("Uninstall SpaceWiz"));
        assert!(is_uninstaller("SpaceWiz-Uninstaller"));
        assert!(is_uninstaller("unins000"));
        assert!(!is_uninstaller("SpaceWiz"));
    }

    #[test]
    fn search_results_keep_ranked_unicode_paths_and_map_directories() {
        let output = r#"{"results":[
            {"kind":"directory","path":"C:\\Prüfung"},
            {"kind":"file","path":"C:\\Prüfung\\résumé.txt"},
            {"kind":"file","path":"C:\\Prüfung\\résumé.txt"},
            {"kind":"file","path":"relative.txt"},
            {"kind":"future-kind","path":"C:\\Other"}
        ]}"#;
        let results = parse_search_results(output.as_bytes()).unwrap();

        assert_eq!(results.len(), 2);
        assert_eq!(results[0].kind, Kind::Folder);
        assert_eq!(results[0].label, "Prüfung");
        assert_eq!(results[1].kind, Kind::File);
        assert_eq!(results[1].path, PathBuf::from(r"C:\Prüfung\résumé.txt"));
    }

    #[test]
    fn search_results_keep_exact_windows_paths_with_unpaired_surrogates() {
        let mut path_utf16: Vec<_> = r"C:\file_".encode_utf16().collect();
        path_utf16.push(0xD800);
        path_utf16.extend(".txt".encode_utf16());
        let output = serde_json::json!({"results": [{
            "kind": "file",
            "path": r"C:\file_�.txt",
            "path_utf16": path_utf16,
        }]});

        let results = parse_search_results(output.to_string().as_bytes()).unwrap();

        assert_eq!(
            results[0]
                .path
                .as_os_str()
                .encode_wide()
                .collect::<Vec<_>>(),
            path_utf16
        );
    }

    #[test]
    fn search_results_are_bounded_and_invalid_responses_are_rejected() {
        let results: Vec<_> = (0..20)
            .map(|index| serde_json::json!({"kind": "file", "path": format!(r"C:\file{index}")}))
            .collect();
        let output = serde_json::json!({"results": results}).to_string();

        assert_eq!(
            parse_search_results(output.as_bytes()).unwrap().len(),
            SEARCH_LIMIT
        );
        assert_eq!(
            parse_search_results(br#"{"results":[]}"#).unwrap(),
            Vec::new()
        );
        assert!(parse_search_results(br#"{"unexpected":[]}"#).is_err());
    }
}
