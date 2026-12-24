pub(crate) mod ops;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsString, c_void};
use std::io::Read;
use std::mem::size_of;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::time::{Duration, Instant};

use eframe::egui::ColorImage;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, FreeLibrary, HMODULE, HRSRC, HWND, LPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, GetObjectW, SelectObject,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, GetDriveTypeW, WIN32_FIND_DATAW,
};
use windows_sys::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize, STGM_READ,
};
use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows_sys::Win32::System::LibraryLoader::{
    EnumResourceNamesW, FindResourceW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE,
    LoadLibraryExW, LoadResource, LockResource, SizeofResource,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::Shell::{SHDefExtractIconW, SLGP_RAWPATH, ShellLink};
#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::GetClassLongPtrW;
#[cfg(target_pointer_width = "32")]
use windows_sys::Win32::UI::WindowsAndMessaging::GetClassLongW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CopyIcon, CreateIconFromResourceEx, DI_NORMAL, DestroyIcon, DrawIconEx, EnumChildWindows,
    EnumWindows, GCLP_HICON, GCLP_HICONSM, GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetDesktopWindow,
    GetForegroundWindow, GetIconInfo, GetLastActivePopup, GetShellWindow, GetWindow,
    GetWindowLongW, GetWindowTextW, GetWindowThreadProcessId, HICON, ICON_BIG, ICON_SMALL,
    ICONINFO, IsIconic, IsWindowVisible, RT_GROUP_ICON, RT_ICON, SMTO_ABORTIFHUNG, SMTO_BLOCK,
    SMTO_ERRORONEXIT, SW_MINIMIZE, SW_RESTORE, SendMessageTimeoutW, SetForegroundWindow,
    ShowWindowAsync, WM_GETICON, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};
use windows_sys::core::{GUID, HRESULT, PCWSTR, PWSTR};

// The taskbar uses up to 26 logical pixels. Keep artwork suitable for 250% DPI.
const PREFERRED_ICON_EDGE: usize = 64;
const RETAINED_ICON_EDGE: usize = 80;
const MAX_ICON_EDGE: usize = 256;
const MAX_ICON_RESOURCE_BYTES: usize = 1024 * 1024;
const MAX_ICO_FILE_BYTES: usize = 8 * MAX_ICON_RESOURCE_BYTES;
const MAX_ICON_FRAMES: usize = 256;
const ICON_CACHE_CAPACITY: usize = 256;
const ICON_SCAN_BUDGET: Duration = Duration::from_millis(100);
const ICON_MESSAGE_TIMEOUT_MS: u32 = 35;

#[derive(Clone)]
pub struct Task {
    pub id: isize,
    /// Owner of the top-level HWND. A packaged child can use a different PID.
    pub pid: u32,
    pub title: String,
    pub app: String,
    pub package: Option<PathBuf>,
    pub sunset_id: Option<&'static str>,
    pub icon: Option<Arc<ColorImage>>,
    pub minimized: bool,
}

struct IconEntry {
    image: Option<Arc<ColorImage>>,
    refresh_after: Instant,
    misses: u8,
}

type IconResult = (PathBuf, Option<Arc<ColorImage>>);

struct FileIcons {
    jobs: SyncSender<PathBuf>,
    results: Receiver<IconResult>,
    // A missing image also records an in-flight lookup or a file without artwork.
    images: HashMap<PathBuf, Option<Arc<ColorImage>>>,
}

impl FileIcons {
    fn start() -> Option<Self> {
        let (jobs, queued) = mpsc::sync_channel::<PathBuf>(8);
        let (finished, results) = mpsc::channel();
        std::thread::Builder::new()
            .name("shellwiz-executable-icons".into())
            .spawn(move || {
                for path in queued {
                    let image = app_icon(&path).map(Arc::new);
                    if finished.send((path, image)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            jobs,
            results,
            images: HashMap::new(),
        })
    }

    fn get(&mut self, path: &Path) -> Option<Arc<ColorImage>> {
        if let Some(image) = self.images.get(path) {
            return image.clone();
        }
        if self.images.len() < ICON_CACHE_CAPACITY && self.jobs.try_send(path.to_owned()).is_ok() {
            self.images.insert(path.to_owned(), None);
        }
        None
    }
}

thread_local! {
    static ICONS: RefCell<HashMap<(isize, u32), IconEntry>> = RefCell::default();
    static FILE_ICONS: RefCell<Option<FileIcons>> = const { RefCell::new(None) };
}

pub fn scan() -> Vec<Task> {
    let mut windows: Vec<HWND> = Vec::new();
    // EnumWindows calls back synchronously while the vector is on this stack.
    unsafe {
        EnumWindows(
            Some(collect_window),
            (&mut windows as *mut Vec<HWND>) as LPARAM,
        )
    };
    let own_pid = unsafe { GetCurrentProcessId() };
    let desktop = unsafe { GetDesktopWindow() };
    let shell = unsafe { GetShellWindow() };
    let mut executables = HashMap::new();
    let mut pending = Vec::new();

    for hwnd in windows {
        let pid = window_pid(hwnd);
        if pid == 0
            || (pid == own_pid && window_title(hwnd) != crate::settings::TITLE)
            || hwnd == desktop
            || hwnd == shell
            || unsafe { IsWindowVisible(hwnd) } == 0
            || !is_task_style(extended_style(hwnd), !owner(hwnd).is_null())
        {
            continue;
        }

        let class = window_class(hwnd);
        if is_shell_class(&class) || is_cloaked(hwnd) {
            continue;
        }

        let title = window_title(hwnd);
        if title.is_empty() || is_shellwiz_name(&title) {
            continue;
        }

        let app_window = if class == "ApplicationFrameWindow" {
            packaged_app_window(hwnd)
        } else {
            None
        };
        let app_pid = app_window.map_or(pid, window_pid);
        let (executable, process_package) = executables
            .entry(app_pid)
            .or_insert_with(|| process_paths(app_pid));
        let name = executable.as_ref().map(|path| path.to_string_lossy());
        let Some(app) = task_app(name.as_deref().and_then(executable_stem), &title) else {
            continue;
        };
        let package = if class == "ApplicationFrameWindow"
            || app.eq_ignore_ascii_case("ApplicationFrameHost")
        {
            crate::package_icon::frame_path(hwnd)
        } else {
            None
        }
        .or_else(|| process_package.clone());
        let sunset_id = crate::sunset::window_id(executable.as_deref(), package.as_deref());
        pending.push((
            Task {
                id: hwnd as isize,
                pid,
                title,
                app,
                package,
                sunset_id,
                icon: None,
                minimized: unsafe { IsIconic(hwnd) } != 0,
            },
            app_window,
            // The frame host executable is shared by unrelated packaged apps.
            (class != "ApplicationFrameWindow" || app_window.is_some()).then_some(app_pid),
        ));
    }

    ICONS.with_borrow_mut(|icons| {
        let active: HashSet<_> = pending
            .iter()
            .map(|(task, _, _)| (task.id, task.pid))
            .collect();
        icons.retain(|key, _| active.contains(key));
        let deadline = Instant::now() + ICON_SCAN_BUDGET;
        for (task, app_window, _) in &mut pending {
            let key = (task.id, task.pid);
            let entry = icons.get(&key);
            task.icon = entry.and_then(|entry| entry.image.clone());
            if entry.is_some_and(|entry| Instant::now() < entry.refresh_after)
                || Instant::now() >= deadline
                || (entry.is_none() && icons.len() >= ICON_CACHE_CAPACITY)
            {
                continue;
            }

            let hwnd = task.id as HWND;
            let mut image = app_window.and_then(|hwnd| window_icon(hwnd, deadline));
            if icon_edge(image.as_ref()) < PREFERRED_ICON_EDGE {
                prefer_larger(&mut image, window_icon(hwnd, deadline));
            }
            if let Some(image) = image {
                task.icon = Some(Arc::new(image));
            }
            // A new top-level window can precede WM_SETICON by several frames.
            // Retry early while the app initializes, then back off for iconless apps.
            let misses = if task.icon.is_some() {
                0
            } else {
                entry.map_or(1, |old| old.misses.saturating_add(1))
            };
            let delay = match misses {
                0 => Duration::from_secs(60),
                1..=3 => Duration::from_millis(450),
                _ => Duration::from_secs(15),
            };
            icons.insert(
                key,
                IconEntry {
                    image: task.icon.clone(),
                    refresh_after: Instant::now() + delay,
                    misses,
                },
            );
        }
    });

    FILE_ICONS.with_borrow_mut(|file_icons| {
        let path_for = |pid: Option<u32>| executables.get(&pid?)?.0.as_deref();
        if file_icons.is_none()
            && pending.iter().any(|(task, _, pid)| {
                icon_edge(task.icon.as_deref()) < PREFERRED_ICON_EDGE && path_for(*pid).is_some()
            })
        {
            *file_icons = FileIcons::start();
        }
        let Some(file_icons) = file_icons else {
            return;
        };
        let active_paths: HashSet<_> = pending
            .iter()
            .filter_map(|(_, _, pid)| path_for(*pid))
            .collect();
        file_icons
            .images
            .retain(|path, _| active_paths.contains(path.as_path()));
        for (path, image) in file_icons.results.try_iter() {
            if let Some(entry) = file_icons.images.get_mut(&path) {
                *entry = image;
            }
        }
        for (task, _, pid) in &mut pending {
            let edge = icon_edge(task.icon.as_deref());
            if edge < PREFERRED_ICON_EDGE
                && let Some(path) = path_for(*pid)
                && let Some(image) = file_icons.get(path)
                && icon_edge(Some(&image)) > edge
            {
                task.icon = Some(image);
            }
        }
    });

    let mut tasks: Vec<_> = pending.into_iter().map(|(task, _, _)| task).collect();
    tasks.sort_unstable_by(|left, right| left.app.cmp(&right.app).then(left.id.cmp(&right.id)));
    tasks
}

pub fn foreground() -> isize {
    let mut hwnd = unsafe { GetForegroundWindow() };
    for _ in 0..16 {
        if hwnd.is_null() || extended_style(hwnd) & WS_EX_APPWINDOW != 0 {
            break;
        }
        let parent = owner(hwnd);
        if parent.is_null() || unsafe { IsWindowVisible(parent) } == 0 {
            break;
        }
        hwnd = parent;
    }
    hwnd as isize
}

pub fn switch_to(task: &Task, minimize_active: bool) -> Result<(), String> {
    let hwnd = action_window(task.id)?;
    if window_pid(hwnd) != task.pid || is_cloaked(hwnd) || is_shell_class(&window_class(hwnd)) {
        return Err("The window is no longer available on this desktop.".into());
    }
    if minimize_active && unsafe { IsIconic(hwnd) } == 0 {
        minimize(task.id)
    } else {
        activate(task.id)
    }
}

pub fn activate(id: isize) -> Result<(), String> {
    let hwnd = action_window(id)?;
    if unsafe { IsIconic(hwnd) } != 0 {
        // SW_RESTORE also activates the window. Queue it on the owning UI thread.
        if unsafe { ShowWindowAsync(hwnd, SW_RESTORE) } == 0 {
            return Err("Windows could not restore the window.".to_owned());
        }
        // A foreground request before the asynchronous restore is processed
        // can be discarded. Wait briefly on a worker; never stall the taskbar.
        let pid = window_pid(hwnd);
        std::thread::spawn(move || {
            let hwnd = id as HWND;
            let deadline = Instant::now() + Duration::from_millis(450);
            while Instant::now() < deadline {
                if window_pid(hwnd) != pid {
                    return;
                }
                if unsafe { IsIconic(hwnd) } == 0 {
                    let foreground_now = foreground();
                    if foreground_now != id
                        && (foreground_now == 0
                            || window_pid(foreground_now as HWND)
                                == unsafe { GetCurrentProcessId() }
                            || is_shellwiz_name(&window_title(foreground_now as HWND)))
                    {
                        unsafe {
                            SetForegroundWindow(hwnd);
                        }
                    }
                    return;
                }
                std::thread::sleep(Duration::from_millis(12));
            }
        });
        return Ok(());
    }

    // A modal dialog may be the only enabled window in this owner chain.
    let popup = unsafe { GetLastActivePopup(hwnd) };
    let target = if !popup.is_null()
        && unsafe { IsWindowVisible(popup) } != 0
        && unsafe { IsWindowEnabled(popup) } != 0
    {
        popup
    } else {
        hwnd
    };
    if foreground() == id || unsafe { SetForegroundWindow(target) } != 0 {
        Ok(())
    } else {
        Err("Windows did not grant focus to the window.".to_owned())
    }
}

pub fn minimize(id: isize) -> Result<(), String> {
    let hwnd = action_window(id)?;
    if unsafe { IsIconic(hwnd) } != 0 || unsafe { ShowWindowAsync(hwnd, SW_MINIMIZE) } != 0 {
        Ok(())
    } else {
        Err("Windows could not minimize the window.".to_owned())
    }
}

fn action_window(id: isize) -> Result<HWND, String> {
    let hwnd = id as HWND;
    let pid = window_pid(hwnd);
    if pid != 0
        && (pid != unsafe { GetCurrentProcessId() } || window_title(hwnd) == crate::settings::TITLE)
        && unsafe { IsWindowVisible(hwnd) } != 0
    {
        Ok(hwnd)
    } else {
        Err("The window is no longer available.".to_owned())
    }
}

unsafe extern "system" fn collect_window(hwnd: HWND, data: LPARAM) -> i32 {
    unsafe { &mut *(data as *mut Vec<HWND>) }.push(hwnd);
    1
}

fn window_pid(hwnd: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

fn extended_style(hwnd: HWND) -> u32 {
    unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 }
}

fn owner(hwnd: HWND) -> HWND {
    unsafe { GetWindow(hwnd, GW_OWNER) }
}

fn is_task_style(style: u32, owned: bool) -> bool {
    style & WS_EX_TOOLWINDOW == 0
        && (style & WS_EX_APPWINDOW != 0 || (!owned && style & WS_EX_NOACTIVATE == 0))
}

fn is_cloaked(hwnd: HWND) -> bool {
    let mut cloaked = 0u32;
    let status = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    status >= 0 && cloaked != 0
}

fn window_class(hwnd: HWND) -> String {
    let mut name = [0; 256];
    let length = unsafe { GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

fn window_title(hwnd: HWND) -> String {
    let mut title = [0; 1024];
    // For another process's top-level window, this reads the system caption.
    let length = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
    String::from_utf16_lossy(&title[..length.max(0) as usize])
        .trim()
        .to_owned()
}

fn is_shell_class(class: &str) -> bool {
    matches!(
        class,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

fn is_shellwiz_name(name: &str) -> bool {
    name.get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ShellWiz"))
}

fn is_shell_process(executable: &str) -> bool {
    is_shellwiz_name(executable)
        || matches!(
            executable.to_ascii_lowercase().as_str(),
            "shellexperiencehost"
                | "startmenuexperiencehost"
                | "textinputhost"
                | "searchhost"
                | "searchapp"
                | "lockapp"
        )
}

fn task_app(executable: Option<&str>, title: &str) -> Option<String> {
    let Some(executable) = executable else {
        return Some("Application".to_owned());
    };
    if executable.eq_ignore_ascii_case("shellwiz") && title == crate::settings::TITLE {
        Some("ShellWiz Settings".to_owned())
    } else if executable.eq_ignore_ascii_case("shellwiz") && title.starts_with("FileWiz") {
        Some("FileWiz".to_owned())
    } else if is_shell_process(executable) {
        None
    } else {
        Some(display_name(executable))
    }
}

fn packaged_app_window(hwnd: HWND) -> Option<HWND> {
    let mut child: HWND = null_mut();
    unsafe {
        EnumChildWindows(
            hwnd,
            Some(find_packaged_app),
            (&mut child as *mut HWND) as LPARAM,
        )
    };
    (!child.is_null()).then_some(child)
}

unsafe extern "system" fn find_packaged_app(hwnd: HWND, data: LPARAM) -> i32 {
    if window_class(hwnd) == "Windows.UI.Core.CoreWindow" {
        unsafe { *(data as *mut HWND) = hwnd };
        0
    } else {
        1
    }
}

/// The executable is a fallback for desktop apps with no Start menu entry.
/// Never replay command lines or treat a Windows frame host as the app.
pub(crate) fn relaunch_entry(task: &Task) -> Option<crate::catalog::Entry> {
    let hwnd = action_window(task.id).ok()?;
    if task.pid == 0
        || window_pid(hwnd) != task.pid
        || window_class(hwnd) == "ApplicationFrameWindow"
    {
        return None;
    }
    let (path, _) = process_paths(task.pid);
    let path = path?;
    let stem = path.file_stem()?.to_str()?;
    if window_pid(hwnd) != task.pid
        || !path.is_absolute()
        || !has_extension(&path, "exe")
        || is_shell_process(stem)
        || matches!(
            stem.to_ascii_lowercase().as_str(),
            "applicationframehost"
                | "runtimebroker"
                | "dllhost"
                | "rundll32"
                | "svchost"
                | "conhost"
        )
        || display_name(stem) != task.app
    {
        return None;
    }
    Some(crate::catalog::Entry {
        label: task.app.clone(),
        path,
        kind: crate::catalog::Kind::App,
    })
}

fn process_paths(pid: u32) -> (Option<PathBuf>, Option<PathBuf>) {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return (None, None);
    }
    let mut path = [0u16; 2048];
    let mut length = path.len() as u32;
    let result = unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) };
    let executable =
        (result != 0).then(|| PathBuf::from(OsString::from_wide(&path[..length as usize])));
    let mut id = [0u16; 257];
    let mut length = id.len() as u32;
    let status = unsafe { GetApplicationUserModelId(process, &mut length, id.as_mut_ptr()) };
    unsafe { CloseHandle(process) };
    let package = if status == ERROR_SUCCESS {
        id.iter()
            .position(|&unit| unit == 0)
            .and_then(|end| String::from_utf16(&id[..end]).ok())
            .and_then(|id| crate::package_icon::path_from_id(&id))
    } else {
        None
    };
    (executable, package)
}

fn executable_stem(path: &str) -> Option<&str> {
    let file = path.rsplit(['\\', '/']).next()?;
    let stem = match file.rsplit_once('.') {
        Some((stem, extension)) if extension.eq_ignore_ascii_case("exe") => stem,
        _ => file,
    };
    (!stem.is_empty()).then_some(stem)
}

fn display_name(executable: &str) -> String {
    match executable.to_ascii_lowercase().as_str() {
        "filewiz" => "FileWiz",
        "chrome" => "Google Chrome",
        "code" => "Visual Studio Code",
        "explorer" => "File Explorer",
        "firefox" => "Firefox",
        "msedge" => "Microsoft Edge",
        "windowsterminal" => "Windows Terminal",
        "twz" | "taskwiz" => "TaskWiz",
        _ => executable,
    }
    .to_owned()
}

/// Extracts an icon from a local installed app or its Start menu shortcut.
/// Call this on a background worker. Shortcut lookup initializes COM as an STA
/// for the call and supports workers already initialized as an STA.
fn app_icon(path: &Path) -> Option<ColorImage> {
    app_artwork(path).1
}

pub fn app_artwork(path: &Path) -> (Option<&'static str>, Option<ColorImage>) {
    if has_extension(path, "lnk") {
        return local_icon_file(path)
            .and_then(|path| shortcut_artwork(&path))
            .unwrap_or_default();
    }
    (None, extract_icon_resource(path, 0))
}

fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .and_then(|value| value.to_str())
        .is_some_and(|value| value.eq_ignore_ascii_case(extension))
}

fn local_drive_path(path: &Path) -> Option<(u8, std::path::Components<'_>)> {
    let mut components = path.components();
    let Component::Prefix(prefix) = components.next()? else {
        return None;
    };
    let (Prefix::Disk(drive) | Prefix::VerbatimDisk(drive)) = prefix.kind() else {
        return None;
    };
    if components.next() != Some(Component::RootDir) {
        return None;
    }
    Some((drive, components))
}

pub(crate) fn local_icon_file(path: &Path) -> Option<Vec<u16>> {
    const DRIVE_FIXED: u32 = 3;
    let (drive, components) = local_drive_path(path)?;
    let root = [u16::from(drive), u16::from(b':'), u16::from(b'\\'), 0];
    if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_FIXED {
        return None;
    }

    // Check each component before traversing it so a junction or redirector
    // cannot send icon lookup to a remote filesystem.
    let mut local = PathBuf::from(OsString::from_wide(&root[..3]));
    let mut components = components.peekable();
    while let Some(component) = components.next() {
        let Component::Normal(name) = component else {
            return None;
        };
        if name
            .encode_wide()
            .any(|unit| unit == 0 || unit == u16::from(b':'))
        {
            return None;
        }
        local.push(name);
        let metadata = std::fs::symlink_metadata(&local).ok()?;
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return None;
        }
        if components.peek().is_none() {
            return metadata
                .is_file()
                .then(|| local.as_os_str().encode_wide().chain([0]).collect());
        }
    }
    None
}

fn extract_icon_resource(path: &Path, index: i32) -> Option<ColorImage> {
    if !["exe", "dll", "ico", "icl"]
        .into_iter()
        .any(|extension| has_extension(path, extension))
    {
        return None;
    }
    let local_path = local_icon_file(path)?;
    let native = if has_extension(path, "ico") && index == 0 {
        ico_file_icon(&local_path)
    } else {
        IconModule::open(&local_path).and_then(|module| module.image(index))
    };
    if native.is_some() {
        return native;
    }

    // Keep the Shell's traditional extraction for formats such as legacy icon libraries.
    let mut icon = null_mut();
    let status =
        unsafe { SHDefExtractIconW(local_path.as_ptr(), index, 0, &mut icon, null_mut(), 32) };
    let icon = OwnedIcon(icon);
    if status == 0 { icon.image(0) } else { None }
}

fn best_icon_frame(bytes: &[u8], entry_size: usize) -> Option<&[u8]> {
    // ICO files and PE icon groups share this header and the first 12 bytes of each entry.
    if bytes.get(..4)? != [0, 0, 1, 0] {
        return None;
    }
    let count = u16::from_le_bytes([*bytes.get(4)?, *bytes.get(5)?]) as usize;
    if count > MAX_ICON_FRAMES {
        return None;
    }
    bytes
        .get(6..6 + count * entry_size)?
        .chunks_exact(entry_size)
        .min_by_key(|frame| {
            let dimension = |value: u8| {
                if value == 0 {
                    MAX_ICON_EDGE
                } else {
                    usize::from(value)
                }
            };
            let edge = dimension(frame[0]).min(dimension(frame[1]));
            let depth = u16::from_le_bytes([frame[6], frame[7]]);
            (
                edge < PREFERRED_ICON_EDGE,
                edge.abs_diff(PREFERRED_ICON_EDGE),
                std::cmp::Reverse(if depth == 0 { 32 } else { depth }),
            )
        })
}

fn ico_file_icon(path: &[u16]) -> Option<ColorImage> {
    let path = OsString::from_wide(&path[..path.len() - 1]);
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take((MAX_ICO_FILE_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > MAX_ICO_FILE_BYTES {
        return None;
    }
    let frame = best_icon_frame(&bytes, 16)?;
    let length = u32::from_le_bytes(frame[8..12].try_into().ok()?) as usize;
    let offset = u32::from_le_bytes(frame[12..16].try_into().ok()?) as usize;
    resource_icon(bytes.get(offset..offset.checked_add(length)?)?)
}

struct IconModule(HMODULE);

impl IconModule {
    fn open(path: &[u16]) -> Option<Self> {
        // Map resources without executing code or loading the module's dependencies.
        let module = unsafe {
            LoadLibraryExW(
                path.as_ptr(),
                null_mut(),
                LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
            )
        };
        (!module.is_null()).then_some(Self(module))
    }

    fn image(&self, index: i32) -> Option<ColorImage> {
        let group = if index < 0 {
            let id = u16::try_from(index.unsigned_abs()).ok()?;
            unsafe { FindResourceW(self.0, usize::from(id) as PCWSTR, RT_GROUP_ICON) }
        } else {
            let mut selected = (index, null_mut::<c_void>());
            // The enumeration is synchronous. Keep the resource handle, since a
            // named resource's string belongs to the enumeration callback.
            unsafe {
                EnumResourceNamesW(
                    self.0,
                    RT_GROUP_ICON,
                    Some(select_icon_group),
                    (&mut selected as *mut (i32, HRSRC)) as isize,
                )
            };
            selected.1
        };
        let frame = best_icon_frame(self.bytes(group)?, 14)?;
        let id = u16::from_le_bytes([frame[12], frame[13]]);
        let resource = unsafe { FindResourceW(self.0, usize::from(id) as PCWSTR, RT_ICON) };
        resource_icon(self.bytes(resource)?)
    }

    fn bytes(&self, resource: HRSRC) -> Option<&[u8]> {
        if resource.is_null() {
            return None;
        }
        let length = unsafe { SizeofResource(self.0, resource) } as usize;
        if !(1..=MAX_ICON_RESOURCE_BYTES).contains(&length) {
            return None;
        }
        let handle = unsafe { LoadResource(self.0, resource) };
        if handle.is_null() {
            return None;
        }
        let data = unsafe { LockResource(handle) }.cast::<u8>();
        if data.is_null() {
            return None;
        }
        // Resource data is valid until the module mapping is released.
        Some(unsafe { std::slice::from_raw_parts(data, length) })
    }
}

impl Drop for IconModule {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { FreeLibrary(self.0) };
        }
    }
}

unsafe extern "system" fn select_icon_group(
    module: HMODULE,
    kind: PCWSTR,
    name: PCWSTR,
    data: isize,
) -> i32 {
    let (remaining, resource) = unsafe { &mut *(data as *mut (i32, HRSRC)) };
    if *remaining == 0 {
        *resource = unsafe { FindResourceW(module, name, kind) };
        return 0;
    }
    *remaining -= 1;
    1
}

fn resource_icon(bytes: &[u8]) -> Option<ColorImage> {
    if !(1..=MAX_ICON_RESOURCE_BYTES).contains(&bytes.len()) {
        return None;
    }
    // CreateIconFromResourceEx requires DWORD alignment. ICO offsets need not be aligned.
    let mut aligned = Vec::new();
    let data = if bytes.as_ptr().align_offset(4) == 0 {
        bytes.as_ptr()
    } else {
        aligned.resize(bytes.len().div_ceil(4), 0u32);
        let destination = aligned.as_mut_ptr().cast::<u8>();
        unsafe {
            bytes
                .as_ptr()
                .copy_to_nonoverlapping(destination, bytes.len())
        };
        destination
    };
    // Zero requested dimensions with default flags preserve the selected frame.
    let icon = unsafe { CreateIconFromResourceEx(data, bytes.len() as u32, 1, 0x30000, 0, 0, 0) };
    OwnedIcon(icon).image(0)
}

const IID_SHELL_LINK_W: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
const IID_PERSIST_FILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);

// windows-sys supplies COM's raw entry points. These are the vtable prefixes
// through the last methods used for reading a shell link.
#[repr(C)]
struct UnknownVtable {
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    _add_ref: usize,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct PersistFileVtable {
    unknown: UnknownVtable,
    _get_class_id: usize,
    _is_dirty: usize,
    load: unsafe extern "system" fn(*mut c_void, PCWSTR, u32) -> HRESULT,
}

#[repr(C)]
struct ShellLinkVtable {
    unknown: UnknownVtable,
    get_path:
        unsafe extern "system" fn(*mut c_void, PWSTR, i32, *mut WIN32_FIND_DATAW, u32) -> HRESULT,
    _methods_before_get_icon_location: [usize; 12],
    get_icon_location: unsafe extern "system" fn(*mut c_void, PWSTR, i32, *mut i32) -> HRESULT,
}

struct ComPtr<T>(*mut *const T);

impl<T> ComPtr<T> {
    fn raw(&self) -> *mut c_void {
        self.0.cast()
    }

    fn vtable(&self) -> &T {
        unsafe { &**self.0 }
    }
}

impl<T> Drop for ComPtr<T> {
    fn drop(&mut self) {
        // All of the COM interfaces used here inherit IUnknown.
        let unknown = unsafe { &**self.0.cast::<*const UnknownVtable>() };
        unsafe { (unknown.release)(self.raw()) };
    }
}

struct ComApartment;

impl Drop for ComApartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn shortcut_artwork(path: &[u16]) -> Option<(Option<&'static str>, Option<ColorImage>)> {
    use windows::Win32::UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore};
    use windows::core::Interface;

    let mode = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
    if unsafe { CoInitializeEx(null(), mode) } < 0 {
        return None;
    }
    let _apartment = ComApartment;

    let mut link = null_mut();
    let status = unsafe {
        CoCreateInstance(
            &ShellLink,
            null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_SHELL_LINK_W,
            &mut link,
        )
    };
    if status < 0 || link.is_null() {
        return None;
    }
    let link = ComPtr::<ShellLinkVtable>(link.cast());
    let vtable = link.vtable();
    let mut file = null_mut();
    let status =
        unsafe { (vtable.unknown.query_interface)(link.raw(), &IID_PERSIST_FILE, &mut file) };
    if status < 0 || file.is_null() {
        return None;
    }
    let file = ComPtr::<PersistFileVtable>(file.cast());
    if unsafe { (file.vtable().load)(file.raw(), path.as_ptr(), STGM_READ) } < 0 {
        return None;
    }

    let raw = link.raw();
    let shell_link = unsafe { IShellLinkW::from_raw_borrowed(&raw) }?;
    let package_id = shell_link
        .cast::<IPropertyStore>()
        .ok()
        .and_then(|store| crate::package_icon::app_user_model_id(&store));

    // Use the stored path without resolving the link or requesting target file data.
    let mut value = vec![0u16; 32768];
    let status = unsafe {
        (vtable.get_path)(
            link.raw(),
            value.as_mut_ptr(),
            value.len() as i32,
            null_mut(),
            SLGP_RAWPATH as u32,
        )
    };
    let target = (status == 0).then(|| expand_icon_path(&value)).flatten();
    value.fill(0);
    let arguments = if package_id.is_none()
        && target.is_some()
        && unsafe { shell_link.GetArguments(&mut value) }.is_ok()
        && let Some(end) = value.iter().position(|&unit| unit == 0)
    {
        String::from_utf16_lossy(&value[..end])
    } else {
        String::new()
    };
    let identity = crate::sunset::shortcut_id(target.as_deref(), package_id.as_deref(), &arguments);

    value.fill(0);
    let mut index = 0;
    let status = unsafe {
        (vtable.get_icon_location)(
            link.raw(),
            value.as_mut_ptr(),
            value.len() as i32,
            &mut index,
        )
    };
    let image = (status == 0)
        .then(|| expand_icon_path(&value))
        .flatten()
        .and_then(|path| extract_icon_resource(&path, index))
        .or_else(|| target.and_then(|path| extract_icon_resource(&path, 0)));
    Some((identity, image))
}

fn expand_icon_path(value: &[u16]) -> Option<PathBuf> {
    if value.first() == Some(&0) || !value.contains(&0) {
        return None;
    }
    let length = unsafe { ExpandEnvironmentStringsW(value.as_ptr(), null_mut(), 0) };
    if length == 0 || length > 32768 {
        return None;
    }
    let mut path = vec![0; length as usize];
    let written = unsafe { ExpandEnvironmentStringsW(value.as_ptr(), path.as_mut_ptr(), length) };
    if written <= 1 || written > length {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(
        &path[..written as usize - 1],
    )))
}

fn window_icon(hwnd: HWND, deadline: Instant) -> Option<ColorImage> {
    let dpi = unsafe { GetDpiForWindow(hwnd) } as LPARAM;
    let mut image = None;
    let mut query_window = true;
    for (kind, class_index) in [(ICON_BIG, GCLP_HICON), (ICON_SMALL, GCLP_HICONSM)] {
        if query_window {
            let timeout = deadline
                .saturating_duration_since(Instant::now())
                .as_millis()
                .min(u128::from(ICON_MESSAGE_TIMEOUT_MS)) as u32;
            if timeout != 0 {
                let mut result = 0;
                let delivered = unsafe {
                    SendMessageTimeoutW(
                        hwnd,
                        WM_GETICON,
                        kind as usize,
                        dpi,
                        SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
                        timeout,
                        &mut result,
                    )
                };
                query_window = delivered != 0;
                if query_window {
                    let candidate = draw_icon(result as HICON, icon_edge(image.as_ref()));
                    prefer_larger(&mut image, candidate);
                }
            }
        }
        if icon_edge(image.as_ref()) >= PREFERRED_ICON_EDGE {
            break;
        }
        #[cfg(target_pointer_width = "64")]
        let icon = unsafe { GetClassLongPtrW(hwnd, class_index) } as HICON;
        #[cfg(target_pointer_width = "32")]
        let icon = unsafe { GetClassLongW(hwnd, class_index) } as HICON;
        let candidate = draw_icon(icon, icon_edge(image.as_ref()));
        prefer_larger(&mut image, candidate);
        if icon_edge(image.as_ref()) >= PREFERRED_ICON_EDGE {
            break;
        }
    }
    image
}

fn icon_edge(image: Option<&ColorImage>) -> usize {
    image.map_or(0, |image| image.size[0].min(image.size[1]))
}

fn prefer_larger(image: &mut Option<ColorImage>, candidate: Option<ColorImage>) {
    if icon_edge(candidate.as_ref()) > icon_edge(image.as_ref()) {
        *image = candidate;
    }
}

struct OwnedIcon(HICON);

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DestroyIcon(self.0) };
        }
    }
}

impl OwnedIcon {
    fn image(&self, minimum_edge: usize) -> Option<ColorImage> {
        if self.0.is_null() {
            return None;
        }
        let [width, height] = self.dimensions()?;
        if width.min(height) <= minimum_edge {
            return None;
        }
        render_icon(self.0, [width, height])
    }

    fn dimensions(&self) -> Option<[usize; 2]> {
        let mut info = ICONINFO::default();
        if unsafe { GetIconInfo(self.0, &mut info) } == 0 {
            return None;
        }
        let monochrome = info.hbmColor.is_null();
        let bitmap = if monochrome {
            info.hbmMask
        } else {
            info.hbmColor
        };
        let mut details = BITMAP::default();
        let read = unsafe {
            GetObjectW(
                bitmap,
                size_of::<BITMAP>() as i32,
                (&mut details as *mut BITMAP).cast(),
            )
        };
        // GetIconInfo creates independent bitmaps for the caller.
        for bitmap in [info.hbmColor, info.hbmMask] {
            if !bitmap.is_null() {
                unsafe { DeleteObject(bitmap) };
            }
        }
        if read != size_of::<BITMAP>() as i32 {
            return None;
        }
        let width = usize::try_from(details.bmWidth).ok()?;
        // Monochrome icons use one bitmap with stacked AND and XOR masks.
        let height = details.bmHeight.unsigned_abs() as usize / if monochrome { 2 } else { 1 };
        ([width, height]
            .iter()
            .all(|edge| (1..=MAX_ICON_EDGE).contains(edge)))
        .then_some([width, height])
    }
}

fn draw_icon(icon: HICON, minimum_edge: usize) -> Option<ColorImage> {
    if icon.is_null() {
        return None;
    }
    // WM_GETICON and class handles belong to the window. Work on an owned copy.
    OwnedIcon(unsafe { CopyIcon(icon) }).image(minimum_edge)
}

fn render_icon(icon: HICON, [width, height]: [usize; 2]) -> Option<ColorImage> {
    let byte_count = width * height * 4;
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut image = None;
        if !bitmap.is_null() && !bits.is_null() {
            let previous = SelectObject(dc, bitmap);
            if !previous.is_null() && previous as isize != -1 {
                let bits = bits.cast::<u8>();
                let draw = || {
                    let drawn = DrawIconEx(
                        dc,
                        0,
                        0,
                        icon,
                        width as i32,
                        height as i32,
                        0,
                        null_mut(),
                        DI_NORMAL,
                    );
                    GdiFlush();
                    drawn != 0
                };
                // Rendering on two backgrounds recovers opacity for alpha and mask icons.
                bits.write_bytes(0, byte_count);
                if draw() {
                    let black = std::slice::from_raw_parts(bits, byte_count).to_vec();
                    bits.write_bytes(255, byte_count);
                    if draw() {
                        let white = std::slice::from_raw_parts(bits, byte_count);
                        let rgba = recover_rgba(&black, white);
                        image = icon_texture(rgba, [width, height]);
                    }
                }
                SelectObject(dc, previous);
            }
        }
        DeleteDC(dc);
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        image
    }
}

pub(crate) fn icon_texture(rgba: Vec<u8>, [width, height]: [usize; 2]) -> Option<ColorImage> {
    if rgba.as_chunks::<4>().0.iter().all(|pixel| pixel[3] == 0) {
        return None;
    }
    let max_edge = width.max(height);
    if max_edge <= RETAINED_ICON_EDGE {
        return Some(ColorImage::from_rgba_premultiplied([width, height], &rgba));
    }
    // Downsample in premultiplied RGBA so transparent edges stay clean.
    let image = image::RgbaImage::from_raw(width as u32, height as u32, rgba)?;
    let scaled = [width, height].map(|edge| (edge * RETAINED_ICON_EDGE / max_edge).max(1));
    let image = image::imageops::resize(
        &image,
        scaled[0] as u32,
        scaled[1] as u32,
        image::imageops::FilterType::Triangle,
    );
    Some(ColorImage::from_rgba_premultiplied(scaled, image.as_raw()))
}

fn recover_rgba(black: &[u8], white: &[u8]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(black.len());
    for (black, white) in black
        .as_chunks::<4>()
        .0
        .iter()
        .zip(white.as_chunks::<4>().0)
    {
        let transmitted: u16 = (0..3)
            .map(|index| u16::from(white[index].saturating_sub(black[index])))
            .sum();
        let alpha = 255 - ((transmitted + 1) / 3) as u8;
        rgba.extend_from_slice(&[
            black[2].min(alpha),
            black[1].min(alpha),
            black[0].min(alpha),
            alpha,
        ]);
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::CreateIcon;

    #[test]
    fn task_styles_include_plain_and_explicit_app_windows() {
        assert!(is_task_style(0, false));
        assert!(is_task_style(WS_EX_APPWINDOW | WS_EX_NOACTIVATE, true));
        assert!(!is_task_style(0, true));
        assert!(!is_task_style(WS_EX_NOACTIVATE, false));
        assert!(!is_task_style(WS_EX_TOOLWINDOW | WS_EX_APPWINDOW, false));
    }

    #[test]
    fn application_labels_omit_paths_and_exe_suffixes() {
        assert_eq!(
            executable_stem(r"C:\Program Files\Example\Example.App.EXE"),
            Some("Example.App")
        );
        assert_eq!(executable_stem(r"C:\Example.exe\"), None);
        assert_eq!(display_name("explorer"), "File Explorer");
        assert_eq!(display_name("Example.App"), "Example.App");
    }

    #[test]
    fn shell_filters_keep_ordinary_explorer_windows() {
        assert!(is_shell_class("Shell_TrayWnd"));
        assert!(!is_shell_class("CabinetWClass"));
        assert!(is_shell_process("StartMenuExperienceHost"));
        assert!(is_shell_process("shellwiz-desktop"));
        assert!(!is_shell_process("explorer"));
        assert!(is_shellwiz_name("SHELLWIZ Desktop"));
        assert!(!is_shellwiz_name("🪟 ShellWiz"));
    }

    #[test]
    fn shellwiz_files_window_is_a_task() {
        assert_eq!(
            task_app(Some("shellwiz"), crate::settings::TITLE).as_deref(),
            Some("ShellWiz Settings")
        );
        assert_eq!(
            task_app(Some("shellwiz"), "FileWiz").as_deref(),
            Some("FileWiz")
        );
        assert_eq!(
            task_app(Some("SHELLWIZ"), "FileWiz · Downloads").as_deref(),
            Some("FileWiz")
        );
        assert_eq!(task_app(Some("shellwiz"), "Files Viewer"), None);
        assert_eq!(task_app(Some("shellwiz-desktop"), "Files"), None);
        assert_eq!(task_app(Some("editor"), "Files").as_deref(), Some("editor"));
    }

    #[test]
    fn icon_path_shape_must_have_a_local_drive_root() {
        assert!(local_drive_path(Path::new(r"C:\Programs\App.exe")).is_some());
        assert!(local_drive_path(Path::new(r"\\?\C:\Programs\App.exe")).is_some());
        assert!(local_drive_path(Path::new(r"\\server\share\App.exe")).is_none());
        assert!(local_drive_path(Path::new(r"\\?\UNC\server\share\App.exe")).is_none());
        assert!(local_drive_path(Path::new(r"C:App.exe")).is_none());
        assert!(local_drive_path(Path::new(r"App.exe")).is_none());
    }

    #[test]
    fn icon_conversion_preserves_transparency_and_color() {
        let black = [0, 0, 0, 0, 0, 0, 128, 0, 255, 16, 0, 0];
        let white = [255, 255, 255, 0, 127, 127, 255, 0, 255, 16, 0, 0];
        assert_eq!(
            recover_rgba(&black, &white),
            [0, 0, 0, 0, 128, 0, 0, 128, 0, 16, 255, 255]
        );
    }

    #[test]
    fn a_small_window_icon_keeps_its_natural_dimensions() {
        let and_mask = [0; 2 * 24];
        let xor_mask = [255; 2 * 24];
        let icon = OwnedIcon(unsafe {
            CreateIcon(
                null_mut(),
                16,
                24,
                1,
                1,
                and_mask.as_ptr(),
                xor_mask.as_ptr(),
            )
        });
        let image = draw_icon(icon.0, 0).expect("render a borrowed 16 by 24 Windows icon");
        assert_eq!(image.size, [16, 24]);
        assert!(image.pixels.iter().any(|pixel| pixel.a() != 0));
        assert!(draw_icon(icon.0, 16).is_none());
    }

    #[test]
    fn icon_frame_selection_uses_native_sizes_and_color_depth() {
        let mut group = vec![0, 0, 1, 0, 3, 0];
        for (edge, depth) in [(16, 32), (48, 32), (0, 32)] {
            let mut frame = [0; 14];
            frame[0] = edge;
            frame[1] = edge;
            frame[6] = depth;
            group.extend_from_slice(&frame);
        }
        assert_eq!(best_icon_frame(&group, 14).unwrap()[0], 0);
        group[4] = 2;
        group.truncate(6 + 2 * 14);
        assert_eq!(best_icon_frame(&group, 14).unwrap()[0], 48);

        group[6] = 64;
        group[7] = 64;
        group[12] = 8;
        group[20] = 64;
        group[21] = 64;
        assert_eq!(best_icon_frame(&group, 14).unwrap()[6], 32);
        assert!(best_icon_frame(&group[..group.len() - 1], 14).is_none());
    }

    #[test]
    fn ico_art_is_decoded_at_its_resource_size() {
        let ico = include_bytes!("../assets/shellwiz.ico");
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        let sizes: Vec<_> = ico[6..6 + count * 16]
            .as_chunks::<16>()
            .0
            .iter()
            .map(|entry| {
                assert_eq!(entry[0], entry[1]);
                if entry[0] == 0 {
                    256
                } else {
                    usize::from(entry[0])
                }
            })
            .collect();
        assert_eq!(sizes, [16, 24, 32, 48, 64, 128, 256]);
        let frame = best_icon_frame(ico, 16).unwrap();
        let length = u32::from_le_bytes(frame[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(frame[12..16].try_into().unwrap()) as usize;
        let image = resource_icon(&ico[offset..offset + length]).unwrap();
        assert_eq!(image.size, [64, 64]);
        assert!(
            image
                .pixels
                .iter()
                .any(|pixel| (1..255).contains(&pixel.a()))
        );
    }

    #[test]
    fn executable_icon_group_loads_its_native_frame() {
        let exe = std::env::current_exe().unwrap();
        let path: Vec<_> = exe.as_os_str().encode_wide().chain([0]).collect();
        let module = IconModule::open(&path).unwrap();
        let image = module
            .image(0)
            .expect("load the test executable's bundled icon");
        assert_eq!(image.size, [64, 64]);
        assert_eq!(module.image(-1).unwrap().pixels, image.pixels);
    }

    #[test]
    fn shortcut_uses_the_stored_executable_for_sunset_and_icon_location_for_native() {
        use windows::Win32::System::Com::{CoCreateInstance, IPersistFile};
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        use windows::core::{Interface, PCWSTR};

        struct Fixture(PathBuf);
        impl Drop for Fixture {
            fn drop(&mut self) {
                for name in ["Steam.lnk", "custom.ico", "notepad.exe"] {
                    let _ = std::fs::remove_file(self.0.join(name));
                }
                let _ = std::fs::remove_dir(&self.0);
            }
        }

        let timestamp = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("shellwiz-icon-{timestamp}"));
        std::fs::create_dir(&root).unwrap();
        let fixture = Fixture(root);
        let target = fixture.0.join("notepad.exe");
        let icon = fixture.0.join("custom.ico");
        let shortcut = fixture.0.join("Steam.lnk");
        std::fs::write(&target, b"shellwiz icon test").unwrap();
        std::fs::write(&icon, include_bytes!("../assets/shellwiz.ico")).unwrap();
        let wide = |path: &Path| {
            path.as_os_str()
                .encode_wide()
                .chain([0])
                .collect::<Vec<_>>()
        };
        assert!(unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) } >= 0);
        let _apartment = ComApartment;
        unsafe {
            let link: IShellLinkW = CoCreateInstance(
                &ShellLink,
                None,
                windows::Win32::System::Com::CLSCTX_INPROC_SERVER,
            )
            .unwrap();
            link.SetPath(PCWSTR(wide(&target).as_ptr())).unwrap();
            link.SetIconLocation(PCWSTR(wide(&icon).as_ptr()), 0)
                .unwrap();
            let persistence: IPersistFile = link.cast().unwrap();
            persistence
                .Save(PCWSTR(wide(&shortcut).as_ptr()), true)
                .unwrap();
        }
        let (id, image) = app_artwork(&shortcut);
        assert_eq!(id, Some("notepad"));
        let image = image.expect("extract the stored ICO through a shell link");
        assert_eq!(image.size, [64, 64]);
        assert_eq!(image.pixels, app_icon(&icon).unwrap().pixels);
    }

    #[test]
    fn resource_icon_supports_large_png_artwork() {
        use image::ImageEncoder as _;

        let mut png = Vec::new();
        let rgba = [255, 0, 0, 128].repeat(256 * 256);
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(&rgba, 256, 256, image::ExtendedColorType::Rgba8)
            .unwrap();
        let image = resource_icon(&png).expect("decode a PNG-compressed Windows icon");
        assert_eq!(image.size, [80, 80]);
        assert_eq!(image.pixels[0].to_array(), [128, 0, 0, 128]);
    }

    #[test]
    fn large_icons_downsample_in_premultiplied_color() {
        let stripes = [128, 0, 0, 128, 0, 0, 0, 0].repeat(80 * 80);
        let image = icon_texture(stripes, [160, 80]).unwrap();
        assert_eq!(image.size, [80, 40]);
        assert_eq!(image.pixels[10].to_array(), [64, 0, 0, 64]);
    }

    #[test]
    fn window_actions_reject_a_null_handle() {
        assert!(activate(0).is_err());
        assert!(minimize(0).is_err());
    }
}
