use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::null_mut;

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows_sys::Win32::Foundation::{
    APPMODEL_ERROR_NO_PACKAGE, HWND, POINT, RECT, RPC_E_CHANGED_MODE,
};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_NCRENDERING_ENABLED, DWMWINDOWATTRIBUTE,
    DwmGetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO,
    MonitorFromWindow,
};
use windows_sys::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_INFORMATION_CLASS,
    TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenElevation, TokenIntegrityLevel, TokenIsAppContainer,
};
use windows_sys::Win32::Storage::Packaging::Appx::GetPackageFamilyName;
use windows_sys::Win32::System::SystemServices::SECURITY_MANDATORY_HIGH_RID;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_PER_MONITOR_AWARE, GetAwarenessFromDpiAwarenessContext, GetDpiForWindow,
    GetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TITLE_BAR: usize = 0;
const MINIMIZE: usize = 2;
const MAXIMIZE: usize = 3;
const HELP: usize = 4;
const CLOSE: usize = 5;
// Accessibility state bits from TITLEBARINFOEX.
const INVISIBLE: u32 = 0x8000;
const OFFSCREEN: u32 = 0x10000;
const UNAVAILABLE: u32 = 0x0001;

/// A checked standard Win32 caption. Every rectangle uses physical screen pixels.
pub(super) struct Candidate {
    pub(super) hwnd: isize,
    pub(super) pid: u32,
    pub(super) exe: String,
    pub(super) title: String,
    pub(super) caption: RECT,
    pub(super) close: RECT,
    pub(super) maximize: RECT,
    pub(super) minimize: RECT,
    pub(super) icon: Option<RECT>,
    pub(super) maximized: bool,
    pub(super) dpi: u32,
    pub(super) frame: RECT,
    snapshot: Snapshot,
    probe: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Identity {
    pid: u32,
    thread: u32,
    style: u32,
    extended: u32,
}

#[derive(Clone, Copy)]
struct Snapshot {
    identity: Identity,
    window: RECT,
    client: RECT,
    frame: RECT,
    dpi: u32,
    monitor: isize,
    maximized: bool,
}

impl Snapshot {
    fn matches(self, other: Self) -> bool {
        self.identity == other.identity
            && self.dpi == other.dpi
            && self.monitor == other.monitor
            && self.maximized == other.maximized
            && same_rect(self.window, other.window)
            && same_rect(self.client, other.client)
            && same_rect(self.frame, other.frame)
    }
}

/// Full classification includes bounded requests to the target window and a COM desktop query.
/// Call it on the chrome worker, where the per-monitor DPI context is in effect.
pub(super) fn detect(hwnd: isize) -> Option<Candidate> {
    detect_window(hwnd as HWND, false)
}

/// The isolated CLI probe checks classic Win32 geometry on a non-input desktop, where DWM
/// frame attributes and the virtual desktop manager can be unavailable.
pub(super) fn detect_probe(hwnd: isize) -> Option<Candidate> {
    detect_window(hwnd as HWND, true)
}

/// Re-check an existing result without COM or synchronous messages to the target.
pub(super) fn refresh(candidate: &mut Candidate) -> bool {
    let hwnd = candidate.hwnd as HWND;
    let Some(now) = snapshot(hwnd, candidate.probe) else {
        return false;
    };
    if now.identity.pid != candidate.pid || !now.matches(candidate.snapshot) {
        return false;
    }
    let Some(title) = window_title(hwnd) else {
        return false;
    };
    candidate.title = title;
    true
}

fn detect_window(hwnd: HWND, probe: bool) -> Option<Candidate> {
    let before = snapshot(hwnd, probe)?;
    let pid = before.identity.pid;
    let class = window_class(hwnd)?;
    if probe
        && !matches!(
            class.as_str(),
            "wizframeprobestandard" | "wizframeprobecustom"
        )
    {
        return None;
    }
    let exe = process_executable(pid, probe)?;
    if !probe && (excluded_app(&class, &exe) || !on_current_virtual_desktop(hwnd)) {
        return None;
    }

    let mut display = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMonitorInfoW(before.monitor as HMONITOR, &mut display) } == 0 {
        return None;
    }
    let nonclient = caption_band(before, display.rcMonitor)?;
    let info = native_title_bar(hwnd)?;
    let mut controls = title_controls(nonclient, before.window, before.dpi, &info)?;
    // On some Windows builds DefWindowProc uses narrower buttons than those
    // returned by WM_GETTITLEBARINFOEX. Align the drawing to the actual hit
    // zones. Never draw if the three expected hit zones cannot be verified.
    if !hit_at_center(hwnd, controls.minimize, HTMINBUTTON)
        || !hit_at_center(hwnd, controls.maximize, HTMAXBUTTON)
    {
        controls.fit_native_hits(hwnd, before.dpi)?;
    }
    let grab_area = RECT {
        left: info.rcTitleBar.left.max(nonclient.left),
        right: controls.minimize.left,
        top: info.rcTitleBar.top.max(nonclient.top),
        bottom: info.rcTitleBar.bottom.min(nonclient.bottom),
    };
    if !valid_rect(grab_area)
        || !hit_at_center(hwnd, grab_area, HTCAPTION)
        || !hit_at_center(hwnd, controls.minimize, HTMINBUTTON)
        || !hit_at_center(hwnd, controls.maximize, HTMAXBUTTON)
        || !hit_at_center(hwnd, controls.close, HTCLOSE)
    {
        return None;
    }
    let icon = system_menu_rect(hwnd, controls.caption, controls.minimize.left);
    // Discard a result if the target moved, closed, or changed styles during the queries.
    if !snapshot(hwnd, probe)?.matches(before) {
        return None;
    }
    let title = window_title(hwnd)?;
    Some(Candidate {
        hwnd: hwnd as isize,
        pid,
        exe,
        title,
        caption: controls.caption,
        close: controls.close,
        maximize: controls.maximize,
        minimize: controls.minimize,
        icon,
        maximized: before.maximized,
        dpi: before.dpi,
        frame: before.frame,
        snapshot: before,
        probe,
    })
}

fn snapshot(hwnd: HWND, probe: bool) -> Option<Snapshot> {
    // User32 coordinates must be in the same space as the physical DWM bounds.
    if unsafe { GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()) }
        != DPI_AWARENESS_PER_MONITOR_AWARE
    {
        return None;
    }
    let identity = window_identity(hwnd)?;
    let window = rect_from(|out| unsafe { GetWindowRect(hwnd, out) })?;
    let local = rect_from(|out| unsafe { GetClientRect(hwnd, out) })?;
    let mut origin = POINT {
        x: local.left,
        y: local.top,
    };
    let mut end = POINT {
        x: local.right,
        y: local.bottom,
    };
    if unsafe { ClientToScreen(hwnd, &mut origin) == 0 || ClientToScreen(hwnd, &mut end) == 0 } {
        return None;
    }
    let client = RECT {
        left: origin.x,
        top: origin.y,
        right: end.x,
        bottom: end.y,
    };
    let frame = dwm_attribute::<RECT>(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS)
        .filter(|&frame| valid_rect(frame))
        .or_else(|| probe.then_some(window))?;
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL) };
    if monitor.is_null() || !valid_rect(client) || !valid_rect(window) {
        return None;
    }
    // The target may be a system-DPI-aware or DPI-unaware Win32 app, but the overlay
    // is per-monitor aware and draws its caption in the display's physical pixels.
    let dpi = crate::displays::monitor_dpi(monitor);
    if !(96..=768).contains(&dpi) || unsafe { GetDpiForWindow(hwnd) } == 0 {
        return None;
    }

    let cloaked = dwm_attribute::<u32>(hwnd, DWMWA_CLOAKED);
    if cloaked != Some(0) && !(probe && cloaked.is_none()) {
        return None;
    }
    if !probe && !dwm_attribute::<i32>(hwnd, DWMWA_NCRENDERING_ENABLED).is_some_and(|on| on != 0) {
        return None;
    }
    Some(Snapshot {
        identity,
        window,
        client,
        frame,
        dpi,
        monitor: monitor as isize,
        maximized: unsafe { IsZoomed(hwnd) } != 0,
    })
}

fn window_identity(hwnd: HWND) -> Option<Identity> {
    if hwnd.is_null() || unsafe { IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 } {
        return None;
    }
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if thread == 0 || pid == 0 || pid == unsafe { GetCurrentProcessId() } {
        return None;
    }
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    let extended = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    let owned_or_child = unsafe { GetAncestor(hwnd, GA_ROOTOWNER) != hwnd };
    eligible_style(style, extended, owned_or_child).then_some(Identity {
        pid,
        thread,
        style,
        extended,
    })
}

fn eligible_style(style: u32, extended: u32, owned_or_child: bool) -> bool {
    const REQUIRED: u32 = WS_VISIBLE | WS_OVERLAPPEDWINDOW;
    const EXCLUDED: u32 = WS_CHILD | WS_POPUP | WS_DISABLED | WS_MINIMIZE;
    const EXCLUDED_EXTENDED: u32 = WS_EX_TOOLWINDOW
        | WS_EX_NOACTIVATE
        | WS_EX_TOPMOST
        | WS_EX_TRANSPARENT
        | WS_EX_LAYERED
        | WS_EX_DLGMODALFRAME
        | WS_EX_CONTEXTHELP
        | WS_EX_NOREDIRECTIONBITMAP
        | WS_EX_LAYOUTRTL;
    !owned_or_child
        && style & REQUIRED == REQUIRED
        && style & EXCLUDED == 0
        && extended & EXCLUDED_EXTENDED == 0
}

fn window_class(hwnd: HWND) -> Option<String> {
    let mut buffer = [0; 256];
    let len = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    (len > 0 && (len as usize) < buffer.len() - 1)
        .then(|| String::from_utf16_lossy(&buffer[..len as usize]).to_ascii_lowercase())
}

fn window_title(hwnd: HWND) -> Option<String> {
    // GetWindowText reads the stored top-level caption for another process.
    let mut buffer = [0; 1024];
    let len = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    let title = String::from_utf16_lossy(&buffer[..len.max(0) as usize]);
    (!title.trim().is_empty()).then_some(title)
}

fn excluded_app(class: &str, exe: &str) -> bool {
    class.starts_with("chrome_")
        || class.starts_with("cef")
        || class.starts_with("mozilla")
        || class.starts_with("windows.ui.")
        || class.starts_with("microsoft.ui.")
        || class.starts_with("xaml")
        || class.starts_with('#')
        || matches!(
            class,
            "applicationframewindow"
                | "cascadia_hosting_window_class"
                | "desktopwindowxamlsource"
                | "progman"
                | "workerw"
                | "shell_traywnd"
                | "shell_secondarytraywnd"
                | "cabinetwclass"
                | "explorewclass"
        )
        || exe.starts_with("discord")
        || exe.starts_with("shellwiz")
        || matches!(
            exe,
            "applicationframehost.exe"
                | "explorer.exe"
                | "shellexperiencehost.exe"
                | "sihost.exe"
                | "startmenuexperiencehost.exe"
                | "textinputhost.exe"
                | "searchhost.exe"
                | "searchapp.exe"
                | "lockapp.exe"
                | "systemsettings.exe"
                | "chrome.exe"
                | "chromium.exe"
                | "msedge.exe"
                | "brave.exe"
                | "vivaldi.exe"
                | "opera.exe"
                | "firefox.exe"
                | "electron.exe"
                | "code.exe"
                | "code - insiders.exe"
                | "slack.exe"
                | "teams.exe"
                | "ms-teams.exe"
        )
}

fn process_executable(pid: u32, probe: bool) -> Option<String> {
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        return None;
    }
    let process = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut package_len = 0;
    if unsafe { GetPackageFamilyName(process.as_raw_handle(), &mut package_len, null_mut()) }
        != APPMODEL_ERROR_NO_PACKAGE
    {
        return None;
    }
    // Only the two fixture classes on the private test desktop can come
    // from an elevated controller. The live scan always checks the token.
    if !probe && !ordinary_process_token(&process) {
        return None;
    }

    let mut path = [0; 2048];
    let mut len = path.len() as u32;
    if unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut len)
    } == 0
    {
        return None;
    }
    let path = String::from_utf16(&path[..len as usize]).ok()?;
    let exe = path.rsplit(['\\', '/']).next()?.to_lowercase();
    exe.ends_with(".exe").then_some(exe)
}

fn ordinary_process_token(process: &OwnedHandle) -> bool {
    let mut raw = null_mut();
    if unsafe { OpenProcessToken(process.as_raw_handle(), TOKEN_QUERY, &mut raw) } == 0 {
        return false;
    }
    let token = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut elevated = 0u32;
    let mut app_container = 0u32;
    if !token_information(&token, TokenElevation, &mut elevated)
        || elevated != 0
        || !token_information(&token, TokenIsAppContainer, &mut app_container)
        || app_container != 0
    {
        return false;
    }

    // The returned SID is stored after the label in the same buffer. Keep native alignment.
    let mut label = [0usize; 16];
    if !token_information(&token, TokenIntegrityLevel, &mut label) {
        return false;
    }
    unsafe {
        let sid = (*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        if sid.is_null() {
            return false;
        }
        let count = *GetSidSubAuthorityCount(sid);
        count != 0
            && *GetSidSubAuthority(sid, u32::from(count - 1)) < SECURITY_MANDATORY_HIGH_RID as u32
    }
}

fn token_information<T>(token: &OwnedHandle, kind: TOKEN_INFORMATION_CLASS, out: &mut T) -> bool {
    let mut written = 0;
    unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            kind,
            (out as *mut T).cast(),
            size_of::<T>() as u32,
            &mut written,
        ) != 0
    }
}

fn on_current_virtual_desktop(hwnd: HWND) -> bool {
    struct ComInitialization;
    impl Drop for ComInitialization {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    let status = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if status.is_err() && status.0 != RPC_E_CHANGED_MODE {
        return false;
    }
    let _com = if status.is_ok() {
        Some(ComInitialization)
    } else {
        None
    };
    let manager: windows_core::Result<IVirtualDesktopManager> =
        unsafe { CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_INPROC_SERVER) };
    manager.is_ok_and(|manager| unsafe {
        manager
            .IsWindowOnCurrentVirtualDesktop(windows::Win32::Foundation::HWND(hwnd))
            .is_ok_and(|current| current.as_bool())
    })
}

fn caption_band(window: Snapshot, monitor: RECT) -> Option<RECT> {
    let frame = window.frame;
    let client = window.client;
    if !contains(window.window, frame)
        || !contains(window.window, client)
        || (!window.maximized && contains(frame, monitor))
    {
        return None;
    }
    let band = RECT {
        bottom: client.top,
        ..frame
    };
    let height = band.bottom.saturating_sub(band.top);
    let scaled = |dip: i32| (dip * window.dpi as i32) / 96;
    // A client-drawn caption may leave only a resize strip above the client area.
    // A native menu below the title may make the gap taller than the caption itself.
    if !(scaled(18)..=scaled(90)).contains(&height) || !contains(frame, band) {
        return None;
    }
    Some(band)
}

struct TitleControls {
    caption: RECT,
    minimize: RECT,
    maximize: RECT,
    close: RECT,
}

fn title_controls(
    band: RECT,
    window: RECT,
    dpi: u32,
    info: &TITLEBARINFOEX,
) -> Option<TitleControls> {
    let title = info.rcTitleBar;
    let shown = |index: usize| info.rgstate[index] & (INVISIBLE | OFFSCREEN | UNAVAILABLE) == 0;
    let scaled = |dip: i32| (dip * dpi as i32) / 96;
    let height = title.bottom.saturating_sub(title.top.max(band.top));
    if !shown(TITLE_BAR)
        || !contains(window, title)
        || !(scaled(18)..=scaled(64)).contains(&height)
        || title.top > band.top + scaled(12)
        || title.bottom > band.bottom
        || (shown(HELP) && valid_rect(info.rgrect[HELP]))
    {
        return None;
    }
    let native_caption = RECT {
        // The title rectangle omits the system menu. The safe band supplies its left edge.
        bottom: title.bottom,
        ..band
    };
    let button = |index| {
        let position = info.rgrect[index];
        if !shown(index) || !contains(window, position) || position.bottom > title.bottom {
            return None;
        }
        let visible = intersection(position, native_caption)?;
        let minimum = scaled(12);
        (visible.right - visible.left >= minimum && visible.bottom - visible.top >= minimum)
            .then_some(visible)
    };
    let minimize = button(MINIMIZE)?;
    let maximize = button(MAXIMIZE)?;
    let close = button(CLOSE)?;
    // Preserve the usual ordering, and enough title space for an unambiguous drag hit.
    let min_drag = scaled(28);
    if title.left.saturating_add(min_drag) > minimize.left
        || minimize.right > maximize.left
        || maximize.right > close.left
    {
        return None;
    }
    Some(TitleControls {
        caption: native_caption,
        minimize,
        maximize,
        close,
    })
}

impl TitleControls {
    fn fit_native_hits(&mut self, hwnd: HWND, dpi: u32) -> Option<()> {
        let y = self.close.top + (self.close.bottom - self.close.top) / 2;
        let left_limit = self.minimize.left;
        let mut right = self.close.right;
        for (rect, code) in [
            (&mut self.close, HTCLOSE),
            (&mut self.maximize, HTMAXBUTTON),
            (&mut self.minimize, HTMINBUTTON),
        ] {
            let mut hi = right - (12 * dpi / 96) as i32;
            if hi < left_limit || hit(hwnd, hi, y)? != code {
                return None;
            }
            let mut lo = left_limit;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                if hit(hwnd, mid, y)? == code {
                    hi = mid;
                } else {
                    lo = mid + 1;
                }
            }
            rect.left = lo;
            rect.right = right;
            right = lo;
        }
        (hit(hwnd, right - 1, y)? == HTCAPTION).then_some(())
    }
}

fn native_title_bar(hwnd: HWND) -> Option<TITLEBARINFOEX> {
    let mut info = TITLEBARINFOEX {
        cbSize: size_of::<TITLEBARINFOEX>() as u32,
        ..Default::default()
    };
    // User32 marshals this system message across processes. Identity checks exclude same-process
    // targets, which would otherwise receive a pointer to the caller's stack directly.
    send(
        hwnd,
        WM_GETTITLEBARINFOEX,
        (&mut info as *mut TITLEBARINFOEX) as isize,
    )?;
    Some(info)
}

fn system_menu_rect(hwnd: HWND, caption: RECT, controls_left: i32) -> Option<RECT> {
    let mut info = MENUBARINFO {
        cbSize: size_of::<MENUBARINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetMenuBarInfo(hwnd, OBJID_SYSMENU, 0, &mut info) } == 0
        || info.rcBar.right > controls_left
    {
        return None;
    }
    let icon = intersection(info.rcBar, caption)?;
    hit_at_center(hwnd, icon, HTSYSMENU).then_some(icon)
}

fn hit_at_center(hwnd: HWND, rect: RECT, expected: u32) -> bool {
    let x = rect.left + (rect.right - rect.left) / 2;
    let y = rect.top + (rect.bottom - rect.top) / 2;
    hit(hwnd, x, y) == Some(expected)
}

fn hit(hwnd: HWND, x: i32, y: i32) -> Option<u32> {
    let x = i16::try_from(x).ok()?;
    let y = i16::try_from(y).ok()?;
    let position = u32::from(x as u16) | (u32::from(y as u16) << 16);
    send(hwnd, WM_NCHITTEST, position as isize).map(|code| code as u32)
}

fn send(hwnd: HWND, message: u32, lparam: isize) -> Option<usize> {
    let mut result = 0;
    let ok = unsafe {
        SendMessageTimeoutW(
            hwnd,
            message,
            0,
            lparam,
            SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
            35,
            &mut result,
        )
    };
    (ok != 0).then_some(result)
}

fn dwm_attribute<T: Default>(hwnd: HWND, attribute: DWMWINDOWATTRIBUTE) -> Option<T> {
    let mut value = T::default();
    let status = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            attribute as u32,
            (&mut value as *mut T).cast(),
            size_of::<T>() as u32,
        )
    };
    (status >= 0).then_some(value)
}

fn rect_from(query: impl FnOnce(*mut RECT) -> i32) -> Option<RECT> {
    let mut rect = RECT::default();
    (query(&mut rect) != 0).then_some(rect)
}

fn valid_rect(rect: RECT) -> bool {
    rect.left < rect.right && rect.top < rect.bottom
}

fn contains(outer: RECT, inner: RECT) -> bool {
    valid_rect(inner)
        && outer.left <= inner.left
        && outer.top <= inner.top
        && outer.right >= inner.right
        && outer.bottom >= inner.bottom
}

fn same_rect(left: RECT, right: RECT) -> bool {
    left.left == right.left
        && left.top == right.top
        && left.right == right.right
        && left.bottom == right.bottom
}

fn intersection(left: RECT, right: RECT) -> Option<RECT> {
    let rect = RECT {
        left: left.left.max(right.left),
        top: left.top.max(right.top),
        right: left.right.min(right.right),
        bottom: left.bottom.min(right.bottom),
    };
    valid_rect(rect).then_some(rect)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    fn standard() -> Snapshot {
        Snapshot {
            identity: Identity {
                pid: 123,
                thread: 456,
                style: WS_VISIBLE | WS_OVERLAPPEDWINDOW,
                extended: 0,
            },
            window: rect(-1008, 92, -292, 608),
            frame: rect(-1000, 100, -300, 600),
            client: rect(-1000, 148, -300, 600),
            dpi: 96,
            monitor: 1,
            maximized: false,
        }
    }

    fn native_caption() -> TITLEBARINFOEX {
        let mut info = TITLEBARINFOEX {
            rcTitleBar: rect(-973, 101, -300, 130),
            ..Default::default()
        };
        info.rgstate[HELP] = INVISIBLE;
        info.rgrect[MINIMIZE] = rect(-438, 101, -392, 130);
        info.rgrect[MAXIMIZE] = rect(-392, 101, -346, 130);
        info.rgrect[CLOSE] = rect(-346, 101, -300, 130);
        info
    }

    #[test]
    fn accepts_the_standard_caption_of_an_unowned_win32_window() {
        let window = standard();
        assert!(eligible_style(window.identity.style, 0, false));
        assert!(eligible_style(
            window.identity.style | WS_MAXIMIZE,
            WS_EX_APPWINDOW,
            false
        ));
        assert!(!excluded_app("notepad", "notepad.exe"));
        assert!(!excluded_app("winit", "filewiz.exe"));
        let band = caption_band(window, rect(-1920, 0, 0, 1080)).unwrap();
        let controls = title_controls(band, window.window, window.dpi, &native_caption()).unwrap();
        assert!(same_rect(controls.caption, rect(-1000, 100, -300, 130)));
        assert!(same_rect(controls.close, rect(-346, 101, -300, 130)));
        // The conventional Win32 menu row between the caption and client stays uncovered.
        assert!(controls.caption.bottom < window.client.top);
    }

    #[test]
    fn rejects_nonstandard_windows_even_if_they_have_caption_styles() {
        let style = WS_VISIBLE | WS_OVERLAPPEDWINDOW;
        assert!(!eligible_style(style, 0, true));
        assert!(!eligible_style(style & !WS_VISIBLE, 0, false));
        assert!(!eligible_style(style & !WS_MAXIMIZEBOX, 0, false));
        for flag in [WS_CHILD, WS_POPUP, WS_DISABLED, WS_MINIMIZE] {
            assert!(!eligible_style(style | flag, 0, false));
        }
        for extended in [
            WS_EX_TOOLWINDOW,
            WS_EX_DLGMODALFRAME,
            WS_EX_LAYERED,
            WS_EX_TOPMOST,
            WS_EX_NOACTIVATE,
        ] {
            assert!(!eligible_style(style, extended, false));
        }
        for (class, exe) in [
            ("chrome_widgetwin_1", "any-app.exe"),
            ("discord-window", "discordcanary.exe"),
            ("#32770", "app.exe"),
            ("windows.ui.core.corewindow", "app.exe"),
            ("applicationframewindow", "app.exe"),
            ("shell_traywnd", "app.exe"),
            ("other-window", "electron.exe"),
            ("other-window", "explorer.exe"),
        ] {
            assert!(excluded_app(class, exe), "{class} in {exe}");
        }
    }

    #[test]
    fn rejects_client_drawn_and_fullscreen_geometry() {
        let mut window = standard();
        let monitor = rect(-1920, 0, 0, 1080);
        window.client.top = window.frame.top + 6;
        assert!(caption_band(window, monitor).is_none());

        window.frame = monitor;
        window.window = rect(-1928, -8, 8, 1088);
        window.client = rect(-1920, 31, 0, 1080);
        assert!(caption_band(window, monitor).is_none());
        window.maximized = true;
        assert!(caption_band(window, monitor).is_some());
        window.client.top = 0;
        assert!(caption_band(window, monitor).is_none());
    }

    #[test]
    fn rejects_unavailable_displaced_and_overlapping_caption_controls() {
        let window = standard();
        let band = caption_band(window, rect(-1920, 0, 0, 1080)).unwrap();
        let controls = |info| title_controls(band, window.window, window.dpi, info);

        let mut info = native_caption();
        info.rgstate[MAXIMIZE] = UNAVAILABLE;
        assert!(controls(&info).is_none());

        let mut info = native_caption();
        info.rgrect[CLOSE].bottom = window.client.top + 1;
        assert!(controls(&info).is_none());

        let mut info = native_caption();
        info.rgrect[MAXIMIZE].left -= 10;
        assert!(controls(&info).is_none());

        let mut info = native_caption();
        info.rcTitleBar.top += 20;
        assert!(controls(&info).is_none());
    }
}
