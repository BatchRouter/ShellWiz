//! Window placement for ShellWiz. Native Windows Snap is left in charge of
//! title-bar drags when ShellWiz is running alongside Explorer.
mod popup;

pub use crate::layouts::Command;
use crate::layouts::{self, Manner};
use crate::window_sets;
use std::collections::VecDeque;
use std::mem::size_of;
use std::ptr::null_mut;
use std::time::{Duration, Instant};

use eframe::egui;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    MonitorFromWindow,
};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, IsWindowEnabled, VK_LBUTTON, VK_RBUTTON,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GUI_INMOVESIZE, GUITHREADINFO, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor,
    GetClassNameW, GetCursorPos, GetDesktopWindow, GetForegroundWindow, GetGUIThreadInfo,
    GetShellWindow, GetSystemMetrics, GetWindow, GetWindowLongW, GetWindowPlacement, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed,
    MONITORINFOF_PRIMARY, SM_SWAPBUTTON, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOWNORMAL,
    SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER, SetWindowPlacement,
    SetWindowPos, ShowWindowAsync, WINDOWPLACEMENT, WPF_ASYNCWINDOWPLACEMENT, WS_EX_APPWINDOW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_THICKFRAME,
};

const RECENCY: Duration = Duration::from_secs(12);
const AUTO_POLL: Duration = Duration::from_millis(32);
const RELEASE_TIMEOUT: Duration = Duration::from_millis(220);
const SAVED_LIMIT: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    id: isize,
    pid: u32,
}

impl Target {
    fn hwnd(self) -> HWND {
        self.id as HWND
    }

    fn recheck(self) -> Result<HWND, String> {
        if target(self.hwnd()) == Some(self) {
            Ok(self.hwnd())
        } else {
            Err("The app window is no longer available for snapping.".into())
        }
    }
}

#[derive(Clone, Copy)]
struct Monitor {
    handle: HMONITOR,
    bounds: RECT,
    work: RECT,
    dpi: i32,
    adjusted: bool,
}

impl Monitor {
    fn read(handle: HMONITOR, shell: bool) -> Option<Self> {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if handle.is_null() || unsafe { GetMonitorInfoW(handle, &mut info) } == 0 {
            return None;
        }
        let mut dpi = 96;
        let mut vertical = 96;
        let _ = unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical) };
        let dpi = (dpi as i32).clamp(72, 480);
        let mut work = info.rcWork;
        // The standalone shell draws its bar on the primary display without
        // writing the shared system work area.
        if shell && info.dwFlags & MONITORINFOF_PRIMARY != 0 {
            let bottom = info.rcMonitor.bottom - scaled(crate::bar_h().round() as i32, dpi);
            work.bottom = work.bottom.min(bottom).max(work.top + 1);
        }
        Some(Self {
            handle,
            bounds: info.rcMonitor,
            work,
            dpi,
            adjusted: work.bottom != info.rcWork.bottom,
        })
    }

    fn for_window(target: Target, shell: bool) -> Option<Self> {
        Self::read(
            unsafe { MonitorFromWindow(target.hwnd(), MONITOR_DEFAULTTONEAREST) },
            shell,
        )
    }

    fn at(point: POINT, shell: bool) -> Option<Self> {
        Self::read(
            unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) },
            shell,
        )
    }
}

#[derive(Clone, Copy)]
struct OpenPicker {
    target: Target,
    monitor: Monitor,
    manual: bool,
}

struct Drag {
    target: Target,
    previous: RECT,
    monitor: HMONITOR,
    zoomed: bool,
    movement: Movement,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Movement {
    Waiting,
    Moving,
    Resizing,
}

fn classify_movement(previous: RECT, next: RECT, current: Movement, transition: bool) -> Movement {
    if current == Movement::Resizing || transition {
        return current;
    }
    if (width(previous) - width(next)).abs() > 2 || (height(previous) - height(next)).abs() > 2 {
        return Movement::Resizing;
    }
    if previous.left != next.left || previous.top != next.top {
        Movement::Moving
    } else {
        current
    }
}

struct PendingDrop {
    picker: OpenPicker,
    command: Command,
    since: Instant,
}

struct Saved {
    target: Target,
    original: WINDOWPLACEMENT,
    fullscreen: Option<WINDOWPLACEMENT>,
}

/// Windows places new windows itself, so they are moved afterwards.
pub fn keep_rules(_rules: &[window_sets::Rule]) -> bool {
    false
}

pub fn expect(_app: &str, _manner: &Manner) -> bool {
    false
}

#[derive(Default)]
pub struct Snap {
    recent: Option<(Target, Instant)>,
    shell: bool,
    popup: Option<popup::Popup>,
    open: Option<OpenPicker>,
    drag: Option<Drag>,
    release: Option<PendingDrop>,
    saved: VecDeque<Saved>,
}

/// Where a window was, to bring it back there.
pub type Place = WINDOWPLACEMENT;

impl Snap {
    /// The free part of the display that a window is on.
    pub fn free_around(&self, id: isize, pid: u32) -> Option<layouts::Bounds> {
        let window = Target { id, pid };
        window.recheck().ok()?;
        let work = Monitor::for_window(window, self.shell)?.work;
        Some([work.left, work.top, work.right, work.bottom])
    }

    pub fn place_of(&self, id: isize, pid: u32) -> Option<Place> {
        placement(Target { id, pid }.recheck().ok()?).ok()
    }

    pub fn fill(&self, id: isize, pid: u32, area: layouts::Bounds) -> Result<(), String> {
        let window = Target { id, pid };
        let hwnd = window.recheck()?;
        let monitor = Monitor::for_window(window, self.shell)
            .ok_or("Windows could not find the app’s display.")?;
        let [left, top, right, bottom] = area;
        let area = RECT {
            left,
            top,
            right,
            bottom,
        };
        place_rect(hwnd, monitor, area)
    }

    /// Only Windows itself knows which window is above which.
    pub fn stack(&self) -> Vec<isize> {
        Vec::new()
    }

    /// How this window would open again.
    pub fn manner_of(&self, id: isize, pid: u32) -> Option<Manner> {
        let hwnd = Target { id, pid }.recheck().ok()?;
        let (minimized, maximized) = unsafe { (IsIconic(hwnd) != 0, IsZoomed(hwnd) != 0) };
        let place = if minimized {
            placement(hwnd).ok()?.rcNormalPosition
        } else {
            visible_rect(hwnd)?
        };
        let area = [place.left, place.top, place.right, place.bottom];
        let free = self.free_around(id, pid);
        let mut manner = window_sets::manner(area, free, &window_sets::screens());
        if maximized {
            (manner.maximized, manner.area, manner.part) = (true, None, None);
        }
        manner.minimized = minimized;
        Some(manner)
    }

    /// Puts an open window where it belongs.
    pub fn settle(&self, id: isize, pid: u32, manner: &Manner) -> Result<(), String> {
        let hwnd = Target { id, pid }.recheck()?;
        let now = visible_rect(hwnd).ok_or("Windows could not find the app window.")?;
        let now = [now.left, now.top, now.right, now.bottom];
        let (free, screens) = (self.free_around(id, pid), window_sets::screens());
        if let Some(area) = window_sets::target(manner, now, free, &screens) {
            self.fill(id, pid, area)?;
        }
        if manner.maximized {
            show(hwnd, SW_MAXIMIZE)?;
        }
        if manner.minimized {
            show(hwnd, SW_MINIMIZE)?;
        }
        Ok(())
    }

    /// Workspaces belong to Windows.
    pub fn have_workspaces(&self, _count: usize) -> Result<(), String> {
        Ok(())
    }

    pub fn put_back(&self, id: isize, pid: u32, place: Place) -> Result<(), String> {
        set_placement(Target { id, pid }.recheck()?, place)
    }

    pub fn command(&mut self, command: Command) -> Result<(), String> {
        let foreground = unsafe { GetForegroundWindow() };
        let active = self
            .open
            .filter(|open| open.manual)
            .map(|open| open.target)
            .or_else(|| target(foreground))
            .or_else(|| {
                (pid(foreground) == current_pid())
                    .then_some(self.recent)
                    .flatten()
                    .filter(|(_, observed)| observed.elapsed() <= RECENCY)
                    .map(|(target, _)| target)
            });
        let active = active.ok_or("Activate an app window before using Snap.")?;
        active.recheck()?;
        let monitor = Monitor::for_window(active, self.shell)
            .ok_or("Windows could not find the app’s display.")?;
        self.drag = None;
        self.release = None;
        if command == Command::Picker {
            self.present(OpenPicker {
                target: active,
                monitor,
                manual: true,
            })
        } else {
            self.close();
            self.apply(active, monitor, command)
        }
    }

    pub fn update(&mut self, ctx: &egui::Context, auto_drag: bool) -> Option<String> {
        self.shell = auto_drag;
        if let Some(target) = target(unsafe { GetForegroundWindow() }) {
            self.recent = Some((target, Instant::now()));
        }
        if self.open.is_some()
            && let Some(popup) = &self.popup
        {
            popup.refresh_palette();
        }
        if let Some(open) = self.open.filter(|open| open.manual) {
            ctx.request_repaint_after(Duration::from_millis(40));
            let event = self.popup.as_ref().and_then(popup::Popup::take_event);
            if let Some(event) = event {
                self.close();
                if let popup::Event::Choose(command) = event {
                    return self.apply(open.target, open.monitor, command).err();
                }
            }
            return None;
        }

        if !auto_drag {
            self.drag = None;
            self.release = None;
            self.close();
            return None;
        }
        ctx.request_repaint_after(AUTO_POLL);
        self.update_drag().err()
    }

    fn present(&mut self, open: OpenPicker) -> Result<(), String> {
        let same = self.open.is_some_and(|old| {
            old.target == open.target
                && old.monitor.handle == open.monitor.handle
                && old.manual == open.manual
        });
        if !same {
            let restore = unsafe { IsZoomed(open.target.hwnd()) } != 0
                || self.saved.iter().any(|entry| entry.target == open.target);
            if self.popup.is_none() {
                self.popup = Some(popup::Popup::new()?);
            }
            self.popup
                .as_mut()
                .unwrap()
                .show(open.monitor, open.manual, restore)?;
            self.open = Some(open);
        }
        Ok(())
    }

    fn close(&mut self) {
        if self.open.take().is_some()
            && let Some(popup) = &self.popup
        {
            popup.hide();
        }
    }

    fn update_drag(&mut self) -> Result<(), String> {
        let active_drag = dragging_target();
        let point = cursor();
        if let Some(drop) = self.release.take() {
            if active_drag == Some(drop.picker.target) {
                if drop.since.elapsed() < RELEASE_TIMEOUT {
                    self.release = Some(drop);
                }
            } else if active_drag.is_none() {
                return self.apply(drop.picker.target, drop.picker.monitor, drop.command);
            }
            return Ok(());
        }

        let held = primary_down();
        if !held || active_drag.is_none() {
            let release = if !held {
                self.open
                    .zip(self.popup.as_ref())
                    .zip(point)
                    .and_then(|((open, popup), point)| {
                        popup.command_at(point).map(|command| PendingDrop {
                            picker: open,
                            command,
                            since: Instant::now(),
                        })
                    })
            } else {
                None
            };
            self.drag = None;
            self.close();
            if let Some(drop) = release {
                if active_drag == Some(drop.picker.target) {
                    self.release = Some(drop);
                } else if active_drag.is_none() {
                    self.apply(drop.picker.target, drop.picker.monitor, drop.command)?;
                }
            }
            return Ok(());
        }

        let Some((target, point)) = active_drag.zip(point) else {
            return Ok(());
        };
        let Some((rect, monitor)) = window_rect(target.hwnd()).zip(Monitor::at(point, true)) else {
            self.close();
            return Ok(());
        };
        let zoomed = unsafe { IsZoomed(target.hwnd()) } != 0;
        let movement = match &mut self.drag {
            Some(drag) if drag.target == target => {
                let transition = zoomed != drag.zoomed || monitor.handle != drag.monitor;
                drag.movement = classify_movement(drag.previous, rect, drag.movement, transition);
                drag.previous = rect;
                drag.monitor = monitor.handle;
                drag.zoomed = zoomed;
                drag.movement
            }
            _ => {
                self.close();
                self.drag = Some(Drag {
                    target,
                    previous: rect,
                    monitor: monitor.handle,
                    zoomed,
                    movement: Movement::Waiting,
                });
                Movement::Waiting
            }
        };
        let inside_armed_band = self.open.is_some_and(|open| {
            open.target == target
                && open.monitor.handle == monitor.handle
                && self
                    .popup
                    .as_ref()
                    .is_some_and(|popup| point.y <= popup.bottom() + scaled(18, monitor.dpi))
        });
        if movement == Movement::Moving
            && (in_top_band(point, monitor.bounds, monitor.dpi) || inside_armed_band)
        {
            if let Err(error) = self.present(OpenPicker {
                target,
                monitor,
                manual: false,
            }) {
                if let Some(drag) = &mut self.drag {
                    drag.movement = Movement::Resizing;
                }
                return Err(error);
            }
            if let Some(popup) = &self.popup {
                popup.highlight_at(point);
            }
        } else {
            self.close();
        }
        Ok(())
    }

    fn remember(&mut self, target: Target, placement: WINDOWPLACEMENT) -> &mut Saved {
        if let Some(index) = self.saved.iter().position(|entry| entry.target == target) {
            let item = self.saved.remove(index).unwrap();
            self.saved.push_back(item);
        } else {
            if self.saved.len() == SAVED_LIMIT {
                self.saved.pop_front();
            }
            self.saved.push_back(Saved {
                target,
                original: placement,
                fullscreen: None,
            });
        }
        self.saved.back_mut().unwrap()
    }

    fn apply(&mut self, target: Target, monitor: Monitor, command: Command) -> Result<(), String> {
        let hwnd = target.recheck()?;
        let zoomed = unsafe { IsZoomed(hwnd) } != 0;
        let saved = self.saved.iter().position(|entry| entry.target == target);
        let synthetic_max = saved.is_some_and(|index| self.saved[index].fullscreen.is_some())
            && visible_rect(hwnd)
                .is_some_and(|rect| rect_near(rect, monitor.work, scaled(5, monitor.dpi)));
        match command {
            Command::Restore if zoomed || unsafe { IsIconic(hwnd) } != 0 => show(hwnd, SW_RESTORE),
            Command::Restore => {
                let index = saved.ok_or("The app window has no saved snap position.")?;
                let entry = &mut self.saved[index];
                if let Some(restore) = entry.fullscreen {
                    set_placement(hwnd, restore)?;
                    entry.fullscreen = None;
                } else {
                    set_placement(hwnd, entry.original)?;
                    self.saved.remove(index);
                }
                Ok(())
            }
            Command::Maximize if monitor.adjusted => {
                if !synthetic_max {
                    let before = placement(hwnd)?;
                    place_rect(hwnd, monitor, monitor.work)?;
                    self.remember(target, before).fullscreen = Some(before);
                }
                Ok(())
            }
            Command::Maximize => {
                let current = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
                if current == monitor.handle {
                    show(hwnd, SW_MAXIMIZE)
                } else {
                    let mut normal = placement(hwnd)?;
                    let rect = centered(
                        monitor.work,
                        width(normal.rcNormalPosition),
                        height(normal.rcNormalPosition),
                    );
                    normal.rcNormalPosition = workspace_rect(rect, monitor);
                    normal.showCmd = SW_MAXIMIZE as u32;
                    set_placement(hwnd, normal)
                }
            }
            command => {
                let rect = layout_rect(command, monitor.work).ok_or("Choose a snap layout.")?;
                let before = placement(hwnd)?;
                place_rect(hwnd, monitor, rect)?;
                self.remember(target, before).fullscreen = None;
                Ok(())
            }
        }
    }
}

fn pid(hwnd: HWND) -> u32 {
    if hwnd.is_null() {
        return 0;
    }
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid
}

fn current_pid() -> u32 {
    unsafe { GetCurrentProcessId() }
}

fn eligible_style(style: u32, extended: u32, has_owner: bool) -> bool {
    style & WS_THICKFRAME != 0
        && extended & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) == 0
        && (!has_owner || extended & WS_EX_APPWINDOW != 0)
}

fn eligible_identity(class: &str, title: &str) -> bool {
    !title.is_empty()
        && !title
            .get(..8)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ShellWiz"))
        && !matches!(
            class,
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        )
}

fn target(hwnd: HWND) -> Option<Target> {
    let pid = pid(hwnd);
    if pid == 0 || pid == current_pid() {
        return None;
    }
    unsafe {
        if hwnd == GetShellWindow()
            || hwnd == GetDesktopWindow()
            || GetAncestor(hwnd, GA_ROOT) != hwnd
            || IsWindowVisible(hwnd) == 0
            || IsWindowEnabled(hwnd) == 0
            || IsIconic(hwnd) != 0
            || !eligible_style(
                GetWindowLongW(hwnd, GWL_STYLE) as u32,
                GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
                !GetWindow(hwnd, GW_OWNER).is_null(),
            )
        {
            return None;
        }
    }
    if dwm_value::<u32>(hwnd, DWMWA_CLOAKED as u32).is_some_and(|value| value != 0) {
        return None;
    }
    let mut class = [0; 128];
    let length =
        unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) }.max(0) as usize;
    if !eligible_identity(&String::from_utf16_lossy(&class[..length]), &title(hwnd)) {
        return None;
    }
    Some(Target {
        id: hwnd as isize,
        pid,
    })
}

fn title(hwnd: HWND) -> String {
    let mut value = [0; 512];
    let length =
        unsafe { GetWindowTextW(hwnd, value.as_mut_ptr(), value.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&value[..length]).trim().to_owned()
}

fn dwm_value<T: Default>(hwnd: HWND, attribute: u32) -> Option<T> {
    let mut value = T::default();
    let result = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            attribute,
            (&mut value as *mut T).cast(),
            size_of::<T>() as u32,
        )
    };
    (result >= 0).then_some(value)
}

fn dragging_target() -> Option<Target> {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    if unsafe { GetGUIThreadInfo(0, &mut info) } == 0 || info.flags & GUI_INMOVESIZE == 0 {
        return None;
    }
    target(info.hwndMoveSize)
}

fn primary_down() -> bool {
    let key = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } == 0 {
        VK_LBUTTON
    } else {
        VK_RBUTTON
    };
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

fn cursor() -> Option<POINT> {
    let mut point = POINT::default();
    (unsafe { GetCursorPos(&mut point) } != 0).then_some(point)
}

fn window_rect(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    (unsafe { GetWindowRect(hwnd, &mut rect) } != 0).then_some(rect)
}

fn visible_rect(hwnd: HWND) -> Option<RECT> {
    dwm_value::<RECT>(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32)
        .filter(|rect| width(*rect) > 0 && height(*rect) > 0)
        .or_else(|| window_rect(hwnd))
}

fn placement(hwnd: HWND) -> Result<WINDOWPLACEMENT, String> {
    let mut value = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    if unsafe { GetWindowPlacement(hwnd, &mut value) } == 0 {
        Err("Windows could not read the app’s original position.".into())
    } else {
        Ok(value)
    }
}

fn set_placement(hwnd: HWND, mut value: WINDOWPLACEMENT) -> Result<(), String> {
    value.flags |= WPF_ASYNCWINDOWPLACEMENT;
    if unsafe { SetWindowPlacement(hwnd, &value) } != 0 {
        Ok(())
    } else {
        Err("Windows could not place the app window.".into())
    }
}

fn show(hwnd: HWND, state: i32) -> Result<(), String> {
    if state == SW_MAXIMIZE
        && unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32 & WS_MAXIMIZEBOX == 0
    {
        return Err("This app does not support maximizing.".into());
    }
    if unsafe { ShowWindowAsync(hwnd, state) } != 0 {
        Ok(())
    } else {
        Err("Windows could not change the app’s show state.".into())
    }
}

fn place_rect(hwnd: HWND, monitor: Monitor, desired: RECT) -> Result<(), String> {
    let outer = if let Some((raw, visible)) = window_rect(hwnd).zip(visible_rect(hwnd)) {
        let limit = scaled(16, monitor.dpi);
        RECT {
            left: desired.left - (visible.left - raw.left).clamp(0, limit),
            top: desired.top - (visible.top - raw.top).clamp(0, limit),
            right: desired.right + (raw.right - visible.right).clamp(0, limit),
            bottom: desired.bottom + (raw.bottom - visible.bottom).clamp(0, limit),
        }
    } else {
        desired
    };
    if unsafe { IsZoomed(hwnd) } != 0 || unsafe { IsIconic(hwnd) } != 0 {
        let mut value = placement(hwnd)?;
        value.showCmd = SW_SHOWNORMAL as u32;
        value.rcNormalPosition = workspace_rect(outer, monitor);
        return set_placement(hwnd, value);
    }
    let flags = SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER;
    if unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            outer.left,
            outer.top,
            width(outer),
            height(outer),
            flags,
        )
    } != 0
    {
        Ok(())
    } else {
        Err("Windows could not snap the app window.".into())
    }
}

fn workspace_rect(rect: RECT, monitor: Monitor) -> RECT {
    let x = monitor.work.left - monitor.bounds.left;
    let y = monitor.work.top - monitor.bounds.top;
    RECT {
        left: rect.left - x,
        top: rect.top - y,
        right: rect.right - x,
        bottom: rect.bottom - y,
    }
}

fn layout_rect(command: Command, work: RECT) -> Option<RECT> {
    let [left, top, right, bottom] =
        layouts::zone(command, [work.left, work.top, work.right, work.bottom])?;
    Some(RECT {
        left,
        top,
        right,
        bottom,
    })
}

fn in_top_band(point: POINT, screen: RECT, dpi: i32) -> bool {
    point.x >= screen.left
        && point.x < screen.right
        && point.y >= screen.top
        && point.y < screen.top + scaled(13, dpi)
}

fn scaled(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

fn width(rect: RECT) -> i32 {
    rect.right - rect.left
}

fn height(rect: RECT) -> i32 {
    rect.bottom - rect.top
}

fn centered(rect: RECT, w: i32, h: i32) -> RECT {
    let w = w.clamp(1, width(rect).max(1));
    let h = h.clamp(1, height(rect).max(1));
    let x = rect.left + (width(rect) - w) / 2;
    let y = rect.top + (height(rect) - h) / 2;
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

fn rect_near(actual: RECT, expected: RECT, tolerance: i32) -> bool {
    (actual.left - expected.left).abs() <= tolerance
        && (actual.right - expected.right).abs() <= tolerance
        && (actual.top - expected.top).abs() <= tolerance
        && (actual.bottom - expected.bottom).abs() <= tolerance
}

/// Checks real placement only on the unique disposable, non-input probe desktop.
pub fn verify_window(id: isize, owner_pid: u32) -> Result<(), String> {
    crate::session::ensure_probe_desktop()?;
    let hwnd = id as HWND;
    if owner_pid == 0 || !crate::native::alive(id, owner_pid) {
        return Err("The disposable snap test window is missing.".into());
    }
    let target = target(hwnd).ok_or("The disposable window is not eligible for snap.")?;
    let monitor = Monitor::for_window(target, false).ok_or("The test display is unavailable.")?;
    let original = placement(hwnd)?;
    let original_bounds =
        visible_rect(hwnd).ok_or("The test window’s original bounds are unavailable.")?;
    let expected = layout_rect(Command::Left, monitor.work).unwrap();
    let tolerance = scaled(8, monitor.dpi);
    place_rect(hwnd, monitor, expected)?;
    let snapped = wait_for_rect(target, expected, tolerance);
    set_placement(target.recheck()?, original)?;
    if !wait_for_rect(target, original_bounds, tolerance) {
        return Err("The disposable app did not return to its original bounds.".into());
    }
    if snapped {
        Ok(())
    } else {
        Err("The disposable app did not reach the left snap zone.".into())
    }
}

/// Draws the native picker to a memory bitmap on the isolated probe desktop.
pub fn verify_picker_image() -> Result<egui::ColorImage, String> {
    crate::session::ensure_probe_desktop()?;
    popup::render_probe()
}

fn wait_for_rect(target: Target, expected: RECT, tolerance: i32) -> bool {
    for _ in 0..40 {
        if !crate::native::alive(target.id, target.pid) {
            break;
        }
        if visible_rect(target.hwnd()).is_some_and(|actual| rect_near(actual, expected, tolerance))
        {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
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

    #[test]
    fn quarters_partition_an_offset_odd_sized_work_area() {
        let work = rect(-1599, 21, 0, 922);
        let first = layout_rect(Command::TopLeft, work).unwrap();
        let fourth = layout_rect(Command::BottomRight, work).unwrap();
        assert!(rect_near(first, rect(-1599, 21, -800, 471), 0));
        assert!(rect_near(fourth, rect(-800, 471, 0, 922), 0));
        assert!(rect_near(
            layout_rect(Command::Right, work).unwrap(),
            rect(-800, 21, 0, 922),
            0
        ));
        assert!(layout_rect(Command::Restore, work).is_none());
    }

    #[test]
    fn thirds_and_wide_zones_share_exact_edges_on_an_odd_wide_display() {
        let work = rect(-3441, -24, 0, 1040);
        let left = layout_rect(Command::LeftThird, work).unwrap();
        let center = layout_rect(Command::CenterThird, work).unwrap();
        let right = layout_rect(Command::RightThird, work).unwrap();
        let wide_left = layout_rect(Command::WideLeft, work).unwrap();
        let wide_right = layout_rect(Command::WideRight, work).unwrap();
        assert!(rect_near(left, rect(-3441, -24, -2294, 1040), 0));
        assert_eq!(center.left, left.right);
        assert_eq!(right.left, center.right);
        assert_eq!(right.right, work.right);
        assert!(rect_near(
            wide_left,
            rect(work.left, work.top, center.right, work.bottom),
            0
        ));
        assert!(rect_near(
            wide_right,
            rect(center.left, work.top, work.right, work.bottom),
            0
        ));

        let odd = rect(-4000, -70, -559, 980);
        let third = layout_rect(Command::CenterThird, odd).unwrap();
        assert_eq!((third.left, third.right), (-2853, -1706));
        let remainder = rect(-4000, -70, -558, 980);
        let last = layout_rect(Command::RightThird, remainder).unwrap();
        assert_eq!((last.left, last.right), (-1706, -558));
    }

    #[test]
    fn eligible_styles_reject_owned_surfaces_and_non_resizable_windows() {
        assert!(eligible_style(WS_THICKFRAME, 0, false));
        assert!(eligible_style(WS_THICKFRAME, WS_EX_APPWINDOW, true));
        assert!(!eligible_style(0, 0, false));
        assert!(!eligible_style(WS_THICKFRAME, 0, true));
        assert!(!eligible_style(WS_THICKFRAME, WS_EX_TOOLWINDOW, false));
        assert!(!eligible_identity("WorkerW", "Desktop"));
        assert!(!eligible_identity("NativeApp", "ShellWiz Taskbar"));
        assert!(eligible_identity("NativeApp", "FileWiz"));
    }

    #[test]
    fn edge_trigger_requires_same_display_and_uses_physical_dpi() {
        let screen = rect(-1920, -180, 0, 900);
        assert!(in_top_band(POINT { x: -40, y: -162 }, screen, 144));
        assert!(!in_top_band(POINT { x: -40, y: -159 }, screen, 144));
        assert!(!in_top_band(POINT { x: 0, y: -180 }, screen, 144));
        assert!(!in_top_band(POINT { x: -40, y: -181 }, screen, 144));
    }

    #[test]
    fn resizing_does_not_arm_the_top_drag_picker() {
        let a = rect(40, 100, 440, 500);
        assert_eq!(
            classify_movement(a, rect(40, 95, 440, 495), Movement::Waiting, false),
            Movement::Moving
        );
        assert_eq!(
            classify_movement(a, rect(40, 95, 440, 500), Movement::Waiting, false),
            Movement::Resizing
        );
        assert_eq!(
            classify_movement(a, rect(80, 95, 480, 495), Movement::Resizing, false),
            Movement::Resizing
        );
        assert_eq!(
            classify_movement(a, rect(60, 120, 660, 720), Movement::Moving, true),
            Movement::Moving
        );
    }
}
