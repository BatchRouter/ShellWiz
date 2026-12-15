use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ffi::{OsString, c_void};
use std::mem::size_of;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::ColorImage;
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, SelectObject,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, GetDriveTypeW, WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize, STGM_READ,
};
use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows_sys::Win32::UI::Shell::{SHDefExtractIconW, SLGP_RAWPATH, ShellLink};
#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::UI::WindowsAndMessaging::GetClassLongPtrW;
#[cfg(target_pointer_width = "32")]
use windows_sys::Win32::UI::WindowsAndMessaging::GetClassLongW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DI_NORMAL, DestroyIcon, DrawIconEx, EnumChildWindows, EnumWindows, GCLP_HICON, GCLP_HICONSM,
    GW_OWNER, GWL_EXSTYLE, GetClassNameW, GetDesktopWindow, GetForegroundWindow,
    GetLastActivePopup, GetShellWindow, GetWindow, GetWindowLongW, GetWindowTextW,
    GetWindowThreadProcessId, HICON, ICON_BIG, ICON_SMALL, IsIconic, IsWindowVisible,
    SMTO_ABORTIFHUNG, SMTO_BLOCK, SMTO_ERRORONEXIT, SW_MINIMIZE, SW_RESTORE, SendMessageTimeoutW,
    SetForegroundWindow, ShowWindowAsync, WM_GETICON, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW,
};
use windows_sys::core::{GUID, HRESULT, PCWSTR, PWSTR};

const ICON_SIZE: usize = 32;
const ICON_BYTES: usize = ICON_SIZE * ICON_SIZE * 4;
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
    pub icon: Option<Arc<ColorImage>>,
    pub minimized: bool,
}

struct IconEntry {
    image: Option<Arc<ColorImage>>,
    refresh_after: Instant,
    misses: u8,
}

thread_local! {
    static ICONS: RefCell<HashMap<(isize, u32), IconEntry>> = RefCell::default();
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
            || pid == own_pid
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
        let executable = executables
            .entry(app_pid)
            .or_insert_with(|| process_executable(app_pid));
        let Some(app) = task_app(executable.as_deref(), &title) else {
            continue;
        };
        pending.push((
            Task {
                id: hwnd as isize,
                pid,
                title,
                app,
                icon: None,
                minimized: unsafe { IsIconic(hwnd) } != 0,
            },
            pid,
            app_window,
        ));
    }

    ICONS.with_borrow_mut(|icons| {
        let active: HashSet<_> = pending
            .iter()
            .map(|(task, pid, _)| (task.id, *pid))
            .collect();
        icons.retain(|key, _| active.contains(key));
        let deadline = Instant::now() + ICON_SCAN_BUDGET;
        for (task, pid, app_window) in &mut pending {
            let key = (task.id, *pid);
            let entry = icons.get(&key);
            task.icon = entry.and_then(|entry| entry.image.clone());
            if entry.is_some_and(|entry| Instant::now() < entry.refresh_after)
                || Instant::now() >= deadline
                || (entry.is_none() && icons.len() >= ICON_CACHE_CAPACITY)
            {
                continue;
            }

            let hwnd = task.id as HWND;
            let image = window_icon(hwnd, deadline)
                .or_else(|| app_window.and_then(|hwnd| window_icon(hwnd, deadline)));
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
    if pid != 0 && pid != unsafe { GetCurrentProcessId() } && unsafe { IsWindowVisible(hwnd) } != 0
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
    if executable.eq_ignore_ascii_case("shellwiz") && title.starts_with("FileWiz") {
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

fn process_executable(pid: u32) -> Option<String> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut path = [0u16; 2048];
    let mut length = path.len() as u32;
    let result = unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) };
    unsafe { CloseHandle(process) };
    if result == 0 {
        return None;
    }
    executable_stem(&String::from_utf16_lossy(&path[..length as usize])).map(str::to_owned)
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
        _ => executable,
    }
    .to_owned()
}

/// Extracts an icon from a local installed app or its Start menu shortcut.
/// Call this on a background worker. Shortcut lookup initializes COM as an STA
/// for the call and supports workers already initialized as an STA.
pub fn app_icon(path: &Path) -> Option<ColorImage> {
    if has_extension(path, "lnk") {
        let link_path = local_icon_file(path)?;
        return shortcut_icon(&link_path);
    }
    extract_icon_resource(path, 0)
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

fn local_icon_file(path: &Path) -> Option<Vec<u16>> {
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
    let path = local_icon_file(path)?;
    let mut icon = null_mut();
    let status = unsafe {
        SHDefExtractIconW(
            path.as_ptr(),
            index,
            0,
            &mut icon,
            null_mut(),
            ICON_SIZE as u32,
        )
    };
    let image = if status == 0 { draw_icon(icon) } else { None };
    if !icon.is_null() {
        unsafe { DestroyIcon(icon) };
    }
    image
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

fn shortcut_icon(path: &[u16]) -> Option<ColorImage> {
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

    let mut value = vec![0u16; 32768];
    let mut index = 0;
    let status = unsafe {
        (vtable.get_icon_location)(
            link.raw(),
            value.as_mut_ptr(),
            value.len() as i32,
            &mut index,
        )
    };
    if status == 0
        && let Some(image) =
            expand_icon_path(&value).and_then(|path| extract_icon_resource(&path, index))
    {
        return Some(image);
    }

    // Use the stored path and do not resolve the link or request target file data.
    value.fill(0);
    let status = unsafe {
        (vtable.get_path)(
            link.raw(),
            value.as_mut_ptr(),
            value.len() as i32,
            null_mut(),
            SLGP_RAWPATH as u32,
        )
    };
    if status != 0 {
        return None;
    }
    expand_icon_path(&value).and_then(|path| extract_icon_resource(&path, 0))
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
    for kind in [ICON_SMALL, ICON_BIG] {
        let timeout = deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(u128::from(ICON_MESSAGE_TIMEOUT_MS)) as u32;
        if timeout == 0 {
            break;
        }
        let mut result = 0;
        let delivered = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                kind as usize,
                0,
                SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
                timeout,
                &mut result,
            )
        };
        if delivered == 0 {
            break;
        }
        if let Some(image) = draw_icon(result as HICON) {
            return Some(image);
        }
    }
    [GCLP_HICONSM, GCLP_HICON].into_iter().find_map(|index| {
        #[cfg(target_pointer_width = "64")]
        let icon = unsafe { GetClassLongPtrW(hwnd, index) } as HICON;
        #[cfg(target_pointer_width = "32")]
        let icon = unsafe { GetClassLongW(hwnd, index) } as HICON;
        draw_icon(icon)
    })
}

fn draw_icon(icon: HICON) -> Option<ColorImage> {
    if icon.is_null() {
        return None;
    }
    // Both the window and class HICONs are borrowed. Own only the drawing surface.
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: ICON_SIZE as i32,
                biHeight: -(ICON_SIZE as i32),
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
                        ICON_SIZE as i32,
                        ICON_SIZE as i32,
                        0,
                        null_mut(),
                        DI_NORMAL,
                    );
                    GdiFlush();
                    drawn != 0
                };
                // Rendering on two backgrounds recovers opacity for alpha and mask icons.
                bits.write_bytes(0, ICON_BYTES);
                if draw() {
                    let mut black = [0u8; ICON_BYTES];
                    bits.copy_to_nonoverlapping(black.as_mut_ptr(), ICON_BYTES);
                    bits.write_bytes(255, ICON_BYTES);
                    if draw() {
                        let white = std::slice::from_raw_parts(bits, ICON_BYTES);
                        let rgba = recover_rgba(&black, white);
                        image = Some(ColorImage::from_rgba_premultiplied(
                            [ICON_SIZE, ICON_SIZE],
                            &rgba,
                        ));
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
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDI_APPLICATION, LoadIconW};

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
    fn stock_windows_icon_renders_into_a_texture() {
        let icon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) };
        let image = draw_icon(icon).expect("render the shared Windows application icon");
        assert_eq!(image.size, [ICON_SIZE, ICON_SIZE]);
        assert!(image.pixels.iter().any(|pixel| pixel.a() != 0));
    }

    #[test]
    fn window_actions_reject_a_null_handle() {
        assert!(activate(0).is_err());
        assert!(minimize(0).is_err());
    }
}
