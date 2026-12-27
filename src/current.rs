//! Focus, handoff and layout on the current desktop. Only the separate
//! tray guard can change the visibility of an Explorer taskbar.
use std::{
    mem::size_of,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
    System::Threading::{
        CreateMutexW, MUTEX_MODIFY_STATE, OpenMutexW, OpenProcess,
        PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
    UI::{Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*},
};
use windows_sys::core::{PCWSTR, w};

const BAR: PCWSTR = w!("Local\\ShellWiz.CurrentBar.1");
const KEYS: PCWSTR = w!("Local\\ShellWiz.Keys.1");
pub struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
impl Instance {
    pub fn claim(keys: bool) -> Result<Option<Self>, String> {
        if keys && Self::bar_running() {
            return Ok(None);
        }
        let h = unsafe { CreateMutexW(null_mut(), 0, if keys { KEYS } else { BAR }) };
        if h.is_null() {
            return Err(format!(
                "Opening desktop instance lock: {}",
                std::io::Error::last_os_error()
            ));
        }
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        let guard = Self(h);
        if !already && !keys {
            // A keys-only instance sees BAR on its next frame and exits. Give
            // it time to unregister before this process takes the hotkeys.
            for _ in 0..50 {
                if !Self::exists(KEYS) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(60));
            }
        }
        Ok((!already).then_some(guard))
    }
    pub fn bar_running() -> bool {
        Self::exists(BAR)
    }
    fn exists(name: PCWSTR) -> bool {
        let handle = unsafe { OpenMutexW(MUTEX_MODIFY_STATE, 0, name) };
        if !handle.is_null() {
            drop(Self(handle));
            true
        } else {
            false
        }
    }
}
pub fn explorer_bar() -> isize {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), std::ptr::null()) as isize }
}
pub fn read_only_check() -> Result<(), String> {
    let shell = crate::native::shell_window();
    let tray = explorer_bar();
    if shell == 0 || tray == 0 {
        return Err("No existing Windows shell and taskbar on this desktop.".into());
    }
    let before = crate::native::owner(shell);
    let tasks = crate::tasks::scan();
    let chrome = tasks
        .iter()
        .filter(|t| t.app.to_ascii_lowercase().contains("chrome"))
        .count();
    let stable = tasks
        .iter()
        .filter(|t| crate::native::owner(t.id) != 0)
        .count();
    if !crate::native::alive(shell, before)
        || shell != crate::native::shell_window()
        || tray != explorer_bar()
    {
        return Err("Shell changed during the check.".into());
    }
    let taskbar = crate::native::positioned(tray);
    crate::log(&format!(
        "PASS shared desktop read-only scan: {stable} live app windows, {chrome} Chrome, Explorer PID {before} unchanged, native taskbar {} x {}.",
        taskbar.right - taskbar.left,
        taskbar.bottom - taskbar.top
    ));
    Ok(())
}
pub fn multitasking() -> Result<(), String> {
    let r = unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            w!("ms-settings:multitasking"),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if r as isize <= 32 {
        Err("Could not open Windows Multitasking settings.".into())
    } else {
        Ok(())
    }
}

#[derive(Default)]
pub struct Desktop {
    notify: Option<Instant>,
    tray: TrayHandoff,
    edge: EdgeReveal,
    visibility: Visibility,
    foreground: isize,
    last_app: isize,
    native_keyboard_focus: bool,
    order_check: Option<Instant>,
}
impl Desktop {
    pub fn handing_off(&self) -> bool {
        !matches!(self.tray, TrayHandoff::Idle)
    }
    pub fn show_tray(&mut self) {
        self.tray = TrayHandoff::Waiting(Instant::now() + Duration::from_millis(2500));
    }
    pub fn notices(&mut self) {
        self.notify = Some(Instant::now() + Duration::from_secs(2));
    }
    pub fn poll(
        &mut self,
        host: &mut crate::native::Host,
        ctx: &eframe::egui::Context,
        keys_only: bool,
        closed: bool,
        replacing: bool,
    ) -> Result<(), String> {
        let now = Instant::now();
        if let Some(deadline) = self.notify {
            // A custom notification shortcut might still have Ctrl / Alt held.
            // Never synthesize release events for keys pressed by the user.
            if now >= deadline {
                self.notify = None;
                return Err("Release modifier keys and try again, or press Win+N.".into());
            } else if [VK_LWIN, VK_RWIN, VK_CONTROL, VK_MENU, VK_SHIFT, 0x4e]
                .iter()
                .all(|vk| unsafe { GetAsyncKeyState(*vk as i32) >= 0 })
            {
                self.notify = None;
                open_notifications()?;
            } else {
                ctx.request_repaint_after(Duration::from_millis(28));
            }
        }
        let foreground = unsafe { GetForegroundWindow() } as isize;
        if !closed {
            self.tray = TrayHandoff::Idle;
            self.native_keyboard_focus = false;
            self.present(host, Visibility::Panel, foreground, host.location().1);
            return Ok(());
        }
        if keys_only {
            self.present(host, Visibility::Yielded, foreground, 0);
            return Ok(());
        }

        let (screen, tray) = host.location();
        let mut point = POINT::default();
        let pointer = (unsafe { GetCursorPos(&mut point) } != 0).then_some(point);
        let hover = pointer.map_or(NativeSurface::None, |p| {
            native_surface(unsafe { WindowFromPoint(p) } as isize, tray)
        });
        let active = native_surface(foreground, tray);
        let shell = crate::native::shell_window();
        let app = if foreground == host.handle || crate::native::shared_bar(foreground) {
            self.last_app
        } else if foreground != 0 && active == NativeSurface::None && foreground != shell {
            self.last_app = foreground;
            foreground
        } else {
            if active == NativeSurface::None {
                self.last_app = 0;
            }
            0
        };
        let fullscreen = is_fullscreen(app, screen);
        let explicit_handoff = !matches!(self.tray, TrayHandoff::Idle);
        // Win+T and other native keyboard navigation can focus Explorer's tray
        // directly. An explicit mouse handoff can end when the pointer leaves,
        // even if Explorer keeps its focus after that interaction.
        if active != NativeSurface::Tray
            || explicit_handoff
            || unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE)) < 0 }
        {
            self.native_keyboard_focus = false;
        } else if foreground != self.foreground {
            self.native_keyboard_focus = true;
        }
        // Explorer can reorder the trays under a stationary pointer. Only
        // prolong a handoff if the user requested the native tray.
        let over_tray = hover == NativeSurface::Tray && explicit_handoff;
        let in_flyout = hover == NativeSurface::Flyout || active == NativeSurface::Flyout;
        if self.tray.update(
            now,
            (!replacing || explicit_handoff)
                && (over_tray || in_flyout || self.native_keyboard_focus),
        ) {
            self.edge.reset();
            self.present(host, Visibility::Yielded, foreground, tray);
            ctx.request_repaint_after(Duration::from_millis(60));
            return Ok(());
        }

        let visibility = if fullscreen {
            let bar_height = (crate::bar_h() * ctx.pixels_per_point()).round() as i32;
            ctx.request_repaint_after(Duration::from_millis(60));
            if self.edge.update(app, now, screen, bar_height, pointer) {
                Visibility::Edge
            } else {
                Visibility::Yielded
            }
        } else {
            self.edge.reset();
            Visibility::Ordinary
        };
        self.present(host, visibility, foreground, tray);
        Ok(())
    }

    fn present(
        &mut self,
        host: &mut crate::native::Host,
        visibility: Visibility,
        foreground: isize,
        tray: isize,
    ) {
        let changed = self.visibility != visibility;
        let foreground_changed = self.foreground != foreground;
        self.visibility = visibility;
        self.foreground = foreground;
        host.conceal(visibility == Visibility::Yielded);
        // Explorer may reorder its trays asynchronously, even without a
        // foreground transition. Only raise over our own monitor's tray
        // when it actually moved ahead. Never take keyboard focus.
        let check = self.check_order(visibility, changed || foreground_changed, Instant::now());
        if (visibility == Visibility::Edge && changed)
            || (check
                && tray != 0
                && unsafe { IsWindowVisible(tray as _) } != 0
                && !host.covering(tray))
        {
            host.raise_without_focus();
        }
    }
    fn check_order(&mut self, visibility: Visibility, transition: bool, now: Instant) -> bool {
        if visibility == Visibility::Yielded {
            return false;
        }
        if !transition && self.order_check.is_some_and(|next| now < next) {
            return false;
        }
        self.order_check = Some(now + Duration::from_millis(600));
        true
    }
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum Visibility {
    #[default]
    Ordinary,
    Yielded,
    Edge,
    Panel,
}

#[derive(Default)]
enum TrayHandoff {
    #[default]
    Idle,
    Waiting(Instant),
    Interacting(Instant),
}

impl TrayHandoff {
    fn update(&mut self, now: Instant, using_tray: bool) -> bool {
        if using_tray {
            if !matches!(*self, Self::Idle) {
                *self = Self::Interacting(now + Duration::from_millis(220));
            }
            return true;
        }
        match *self {
            Self::Waiting(deadline) | Self::Interacting(deadline) if now < deadline => true,
            _ => {
                *self = Self::Idle;
                false
            }
        }
    }
}

#[derive(Default)]
struct EdgeReveal {
    app: isize,
    entered: Option<Instant>,
    shown: bool,
}

impl EdgeReveal {
    fn update(
        &mut self,
        app: isize,
        now: Instant,
        screen: RECT,
        height: i32,
        pointer: Option<POINT>,
    ) -> bool {
        if self.app != app {
            *self = Self {
                app,
                ..Self::default()
            };
        }
        let band = if self.shown { height.max(3) } else { 3 };
        if !pointer.is_some_and(|p| {
            p.x >= screen.left
                && p.x < screen.right
                && p.y >= screen.bottom - band
                && p.y < screen.bottom
        }) {
            self.entered = None;
            self.shown = false;
        } else if !self.shown {
            let entered = *self.entered.get_or_insert(now);
            self.shown = now.saturating_duration_since(entered) >= Duration::from_millis(120);
        }
        self.shown
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

fn is_fullscreen(app: isize, screen: RECT) -> bool {
    if app == 0 {
        return false;
    }
    let hwnd = app as HWND;
    let mut bounds = RECT::default();
    unsafe {
        if IsIconic(hwnd) != 0 || IsWindowVisible(hwnd) == 0 {
            return false;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let maximized_with_frame = IsZoomed(hwnd) != 0 && style & (WS_CAPTION | WS_THICKFRAME) != 0;
        let valid = DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut bounds as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        ) >= 0;
        valid && fullscreen_bounds(bounds, screen, maximized_with_frame)
    }
}

fn fullscreen_bounds(bounds: RECT, screen: RECT, maximized_with_frame: bool) -> bool {
    !maximized_with_frame
        && screen.right > screen.left
        && screen.bottom > screen.top
        && bounds.left <= screen.left
        && bounds.top <= screen.top
        && bounds.right >= screen.right
        && bounds.bottom >= screen.bottom
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum NativeSurface {
    None,
    Tray,
    Flyout,
}

fn native_surface(window: isize, tray: isize) -> NativeSurface {
    if window == 0 || tray == 0 {
        return NativeSurface::None;
    }
    let root = unsafe { GetAncestor(window as HWND, GA_ROOT) };
    if root as isize == tray {
        return NativeSurface::Tray;
    }
    if unsafe { GetAncestor(root, GA_ROOTOWNER) } as isize == tray {
        return NativeSurface::Flyout;
    }
    let mut class = [0u16; 96];
    let len = unsafe { GetClassNameW(root, class.as_mut_ptr(), class.len() as i32) };
    if len == 0 {
        return NativeSurface::None;
    }
    let class = String::from_utf16_lossy(&class[..len as usize]);
    let explorer_popup = matches!(
        class.as_str(),
        "NotifyIconOverflowWindow" | "TopLevelWindowForOverflowXamlIsland" | "#32768"
    );
    let xaml_popup = matches!(
        class.as_str(),
        "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "Windows.UI.Composition.DesktopWindowContentBridge"
    );
    let explorer_owned = (explorer_popup || xaml_popup) && {
        let pid = crate::native::owner(root as isize);
        pid != 0 && pid == crate::native::owner(tray)
    };
    if (explorer_owned || (xaml_popup && system_flyout(root))) && same_display(root, tray as HWND) {
        NativeSurface::Flyout
    } else {
        NativeSurface::None
    }
}

fn same_display(a: HWND, b: HWND) -> bool {
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    unsafe {
        MonitorFromWindow(a, MONITOR_DEFAULTTONEAREST)
            == MonitorFromWindow(b, MONITOR_DEFAULTTONEAREST)
    }
}

fn system_flyout(hwnd: HWND) -> bool {
    // On Windows 11 several native flyouts are hosted outside Explorer. A
    // generic XAML class alone also matches ordinary applications.
    let pid = crate::native::owner(hwnd as isize);
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return false;
    }
    let mut path = [0u16; MAX_PATH as usize];
    let mut len = path.len() as u32;
    let found = unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0 };
    unsafe { CloseHandle(process) };
    if !found {
        return false;
    }
    let name = path[..len as usize]
        .rsplit(|&part| part == b'\\' as u16)
        .next()
        .unwrap_or_default();
    let name = String::from_utf16_lossy(name);
    [
        "ShellExperienceHost.exe",
        "StartMenuExperienceHost.exe",
        "ShellHost.exe",
    ]
    .iter()
    .any(|host| name.eq_ignore_ascii_case(host))
}
fn open_notifications() -> Result<(), String> {
    if explorer_bar() == 0 {
        return Err("Windows Notification Center requires Explorer.".into());
    }
    let keys = [
        (VK_LWIN, 0),
        (0x4e, 0),
        (0x4e, KEYEVENTF_KEYUP),
        (VK_LWIN, KEYEVENTF_KEYUP),
    ];
    let events = keys.map(|(key, flags)| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                dwExtraInfo: crate::win_key::CHORD_MARKER,
                ..Default::default()
            },
        },
    });
    let sent = unsafe { SendInput(4, events.as_ptr(), size_of::<INPUT>() as i32) };
    if sent != 4 {
        if sent > 0 {
            let first = if sent == 2 { 2 } else { 3 };
            unsafe {
                SendInput(
                    (4 - first) as u32,
                    events[first..].as_ptr(),
                    size_of::<INPUT>() as i32,
                );
            }
        }
        return Err("Windows could not open notifications. Try Win+N.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn primary() -> RECT {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    }

    #[test]
    fn rechecks_after_late_explorer_raise_but_respects_native_handoffs() {
        let mut desktop = Desktop::default();
        let now = Instant::now();
        let later = now + Duration::from_millis(650);
        assert!(desktop.check_order(Visibility::Ordinary, false, now));
        assert!(!desktop.check_order(
            Visibility::Ordinary,
            false,
            now + Duration::from_millis(200)
        ));
        assert!(desktop.check_order(Visibility::Ordinary, false, later));
        assert!(!desktop.check_order(Visibility::Yielded, true, later));
        assert!(!desktop.check_order(Visibility::Yielded, false, later + Duration::from_secs(3)));
        assert!(desktop.check_order(Visibility::Panel, true, later));
    }

    #[test]
    fn only_a_visible_primary_screen_cover_counts_as_fullscreen() {
        let screen = primary();
        assert!(fullscreen_bounds(screen, screen, false));
        assert!(!fullscreen_bounds(screen, screen, true));
        assert!(!fullscreen_bounds(
            RECT {
                bottom: 1032,
                ..screen
            },
            screen,
            false
        ));
        assert!(!fullscreen_bounds(
            RECT {
                left: 1920,
                right: 3840,
                ..screen
            },
            screen,
            false
        ));
    }

    #[test]
    fn reveal_requires_primary_edge_dwell_and_stays_within_the_bar() {
        let mut edge = EdgeReveal::default();
        let now = Instant::now();
        let screen = primary();
        let bottom = Some(POINT { x: 900, y: 1079 });
        assert!(!edge.update(1, now, screen, 58, bottom));
        assert!(!edge.update(1, now + Duration::from_millis(100), screen, 58, bottom));
        assert!(edge.update(1, now + Duration::from_millis(120), screen, 58, bottom));
        assert!(edge.update(
            1,
            now + Duration::from_millis(130),
            screen,
            58,
            Some(POINT { x: 900, y: 1040 })
        ));
        assert!(!edge.update(
            1,
            now + Duration::from_millis(140),
            screen,
            58,
            Some(POINT { x: 1920, y: 1079 })
        ));
        assert!(!edge.update(2, now + Duration::from_millis(150), screen, 58, bottom));
    }

    #[test]
    fn tray_wait_expires_without_interaction() {
        let now = Instant::now();
        let deadline = now + Duration::from_millis(1200);
        let mut tray = TrayHandoff::Waiting(deadline);
        assert!(tray.update(now, false));
        assert!(!tray.update(deadline, false));
    }

    #[test]
    fn tray_interaction_extends_past_the_wait_and_finishes_after_exit() {
        let now = Instant::now();
        let mut tray = TrayHandoff::Waiting(now + Duration::from_millis(1200));
        assert!(tray.update(now, true));
        let late = now + Duration::from_secs(30);
        assert!(tray.update(late, true));
        assert!(tray.update(late + Duration::from_millis(200), false));
        assert!(!tray.update(late + Duration::from_millis(220), false));
    }
}
