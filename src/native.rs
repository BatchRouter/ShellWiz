//! Windows integration for the shell. No change to Winlogon, Explorer or system preferences.
use crate::Panel;
use eframe::egui;
pub use shellwiz::native::{hwnd, init_dpi};
use std::{
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives},
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

const SHORTCUT: i32 = 0x5ca;
const EXTRA: i32 = 0x611;
const SHELL_KEYS: [(u32, u16, i32); 12] = [
    (MOD_WIN, 0x4e, 31),
    (MOD_WIN, 0x5a, 32),
    (MOD_WIN, VK_LEFT, 33),
    (MOD_WIN, VK_RIGHT, 34),
    (MOD_WIN, VK_UP, 35),
    (MOD_WIN, VK_DOWN, 36),
    (MOD_CONTROL, VK_ESCAPE, 1),
    (MOD_WIN, 0x53, 1),
    (MOD_WIN, 0x45, 3),
    (MOD_WIN, 0x44, 4),
    (MOD_WIN, 0x52, 1),
    (MOD_WIN, 0x49, 6),
];
const APPBAR_CALLBACK: u32 = WM_APP + 721;
const REQUEST: u32 = WM_APP + 720;
static WALL: AtomicIsize = AtomicIsize::new(0);
const BACKDROP_READY: u32 = WM_APP + 722;
pub(crate) const WIN_START: u32 = WM_APP + 723;
static WIN_TAP: AtomicBool = AtomicBool::new(false);
static PENDING: AtomicI32 = AtomicI32::new(0);
static BACKGROUND: AtomicBool = AtomicBool::new(false);
static ADJUST: AtomicBool = AtomicBool::new(false);
static FULLSCREEN: AtomicBool = AtomicBool::new(false);

pub fn shell_window() -> isize {
    unsafe { GetShellWindow() as isize }
}

/// The optional User32 export assigns the desktop window on Windows 11.
/// Never try to supplant an existing shell window, even if a stale shell
/// process came up between the launcher's check and backdrop initialization.
pub fn claim_desktop(hwnd: isize) -> Result<(), String> {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    if shell_window() == hwnd {
        return Ok(());
    }
    if shell_window() != 0 {
        return Err("This desktop already has a Windows shell.".into());
    }
    unsafe {
        let dll = GetModuleHandleW(windows_sys::core::w!("user32.dll"));
        if dll.is_null() {
            return Err("Windows desktop services unavailable.".into());
        }
        let entry = GetProcAddress(dll, c"SetShellWindow".as_ptr().cast())
            .ok_or("Windows does not expose desktop window registration.")?;
        let register: unsafe extern "system" fn(HWND) -> i32 = std::mem::transmute(entry);
        let rc = register(hwnd as HWND);
        if shell_window() != hwnd {
            return Err(format!(
                "Windows refused desktop window registration ({rc})."
            ));
        }
    }
    Ok(())
}
pub struct Disk {
    pub name: String,
    pub path: std::path::PathBuf,
    pub free: u64,
    pub total: u64,
}
pub fn disks() -> Vec<Disk> {
    let mask = unsafe { GetLogicalDrives() };
    let mut data = vec![];
    for i in 2u8..26 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i) as char;
        let name = [letter as u16, 58, 92, 0];
        let (mut free, mut total) = (0, 0);
        // Only fixed drives. A sleeping network share can block for several seconds.
        if unsafe {
            GetDriveTypeW(name.as_ptr()) == 3
                && GetDiskFreeSpaceExW(name.as_ptr(), &mut free, &mut total, null_mut()) != 0
        } && total > 0
        {
            data.push(Disk {
                name: format!("{letter}:"),
                path: format!("{letter}:\\").into(),
                free,
                total,
            });
        }
    }
    data
}
pub fn dpi() -> f32 {
    unsafe { GetDpiForSystem().max(96) as f32 / 96.0 }
}
pub fn primary() -> RECT {
    unsafe {
        RECT {
            left: 0,
            top: 0,
            right: GetSystemMetrics(SM_CXSCREEN),
            bottom: GetSystemMetrics(SM_CYSCREEN),
        }
    }
}
pub fn virtual_screen() -> RECT {
    unsafe {
        let left = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let top = GetSystemMetrics(SM_YVIRTUALSCREEN);
        RECT {
            left,
            top,
            right: left + GetSystemMetrics(SM_CXVIRTUALSCREEN),
            bottom: top + GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
}
pub fn work() -> RECT {
    let mut r = primary();
    unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0);
    }
    r
}
pub fn wallpaper_ready(hwnd: isize, wall: isize) {
    unsafe {
        PostMessageW(hwnd as HWND, BACKDROP_READY, wall as usize, 0);
    }
}
pub fn wallpaper_window() -> isize {
    WALL.swap(0, Ordering::Acquire)
}
pub fn owner(hwnd: isize) -> u32 {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd as HWND, &mut pid);
    }
    pid
}
pub fn toggle_requested() -> i32 {
    PENDING.swap(0, Ordering::Relaxed)
}
pub fn win_start_requested() -> bool {
    WIN_TAP.swap(false, Ordering::AcqRel)
}
pub fn notify(hwnd: isize, num: usize) {
    unsafe {
        // The other process may have to show a window for this.
        AllowSetForegroundWindow(owner(hwnd));
        PostMessageW(hwnd as HWND, REQUEST, num, 0);
    }
}
pub fn alive(hwnd: isize, pid: u32) -> bool {
    let mut owner = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd as HWND, &mut owner);
    }
    owner != 0 && owner == pid
}
pub fn focus(hwnd: isize) -> bool {
    unsafe { SetForegroundWindow(hwnd as HWND) != 0 || GetForegroundWindow() == hwnd as HWND }
}
const SHARED_BAR: windows_sys::core::PCWSTR = windows_sys::core::w!("ShellWiz.SharedBar.1");

/// This hint is only for tracking app focus across our own tool windows.
/// Never use a window property as authorization to control another process.
pub fn shared_bar(hwnd: isize) -> bool {
    hwnd != 0 && unsafe { GetPropW(hwnd as HWND, SHARED_BAR) as isize == hwnd }
}
pub fn dim(hwnd: isize) -> (i32, i32) {
    let mut r = RECT::default();
    unsafe {
        GetClientRect(hwnd as HWND, &mut r);
    }
    (r.right, r.bottom)
}
pub fn positioned(hwnd: isize) -> RECT {
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(hwnd as HWND, &mut r);
    }
    r
}
pub fn hit(hwnd: isize, x: i32, y: i32) -> bool {
    unsafe {
        let r = CreateRectRgn(0, 0, 0, 0);
        if r.is_null() {
            return false;
        }
        let valid = GetWindowRgn(hwnd as HWND, r) > 0 && PtInRegion(r, x, y) != 0;
        DeleteObject(r);
        valid
    }
}
pub fn bottom(hwnd: isize, r: RECT) {
    unsafe {
        SetWindowPos(
            hwnd as HWND,
            HWND_BOTTOM,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOACTIVATE,
        );
    }
}

unsafe extern "system" fn route(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_HOTKEY if wp == crate::win_key::START_ID as usize => {
            crate::win_key::post_start(hwnd as isize);
            return 0;
        }
        WIN_START => {
            // Two taps between frames should leave the menu as it was.
            WIN_TAP.fetch_xor(true, Ordering::Release);
            unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
            return 0;
        }
        WM_HOTKEY if crate::bindings::accept(wp) => return 0,
        WM_HOTKEY if wp == SHORTCUT as usize => {
            PENDING.store(1, Ordering::Release);
            return 0;
        }
        WM_HOTKEY if (EXTRA as usize..EXTRA as usize + SHELL_KEYS.len()).contains(&wp) => {
            PENDING.store(SHELL_KEYS[wp - EXTRA as usize].2, Ordering::Release);
            return 0;
        }
        BACKDROP_READY => {
            WALL.store(wp as isize, Ordering::Release);
            return 0;
        }
        REQUEST => {
            PENDING.store(wp as i32, Ordering::Release);
            return 0;
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => ADJUST.store(true, Ordering::Relaxed),
        APPBAR_CALLBACK if wp == ABN_POSCHANGED as usize => ADJUST.store(true, Ordering::Relaxed),
        APPBAR_CALLBACK if wp == ABN_FULLSCREENAPP as usize => {
            FULLSCREEN.store(lp != 0, Ordering::Relaxed);
            ADJUST.store(true, Ordering::Relaxed);
        }
        WM_WINDOWPOSCHANGING if BACKGROUND.load(Ordering::Relaxed) && lp != 0 => {
            // A desktop click must never raise the wallpaper over its applications.
            let p = unsafe { &mut *(lp as *mut WINDOWPOS) };
            p.hwndInsertAfter = HWND_BOTTOM;
            p.flags &= !SWP_NOZORDER;
        }
        WM_NCDESTROY => unsafe {
            RemoveWindowSubclass(hwnd, Some(route), id);
        },
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

// A floating shell has no full-screen input surface. Windows clips drawing
// to the same region used for hit testing, including egui's hover details.
#[derive(PartialEq, Eq)]
struct Shape {
    bar: [i32; 4],
    menu: Option<[i32; 4]>,
    extra: Vec<[i32; 4]>,
}

pub fn tooltip_bounds(ctx: &egui::Context) -> Option<egui::Rect> {
    // Layer visibility includes the preceding frame. Keep the region only
    // while a tooltip was actually drawn during this pass.
    if egui::Tooltip::seconds_since_last_tooltip(ctx) > 0. {
        return None;
    }
    ctx.memory(|m| {
        m.layer_ids()
            .filter(|layer| layer.order == egui::Order::Tooltip && m.areas().is_visible(layer))
            .filter_map(|layer| m.area_rect(layer.id))
            .filter(|r| r.is_finite() && r.is_positive())
            .last()
    })
}

pub struct Host {
    pub handle: isize,
    display: Option<crate::displays::Display>,
    routed: bool,
    pub hotkey: &'static str,
    pub reserved: bool,
    extra: Vec<i32>,
    pub session: bool,
    shared: bool,
    hidden_by_app: bool,
    last_shape: Option<Shape>,
    room: f32,
    /// The height of the bar that the window was made for.
    bar_h: f32,
}
impl Host {
    pub fn new(
        handle: isize,
        floating: bool,
        session: bool,
        background: bool,
        bind: bool,
        shared: bool,
        display: Option<crate::displays::Display>,
    ) -> Self {
        let h = handle as HWND;
        BACKGROUND.store(background, Ordering::Relaxed);
        let installed = unsafe { SetWindowSubclass(h, Some(route), 123, 0) != 0 };
        if shared {
            unsafe { SetPropW(h, SHARED_BAR, h) };
        }
        if floating || background {
            // Shell chrome shouldn't appear among the apps in Alt+Tab.
            unsafe {
                let style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
                SetWindowLongW(
                    h,
                    GWL_EXSTYLE,
                    ((style | WS_EX_TOOLWINDOW) & !WS_EX_APPWINDOW) as i32,
                );
            }
        }
        let hotkey = if installed && bind && !floating {
            [
                (VK_SPACE, "Ctrl + Alt + Space"),
                (0x57, "Ctrl + Alt + W"),
                (0x4A, "Ctrl + Alt + J"),
            ]
            .into_iter()
            .find(|(key, _)| unsafe {
                RegisterHotKey(
                    h,
                    SHORTCUT,
                    MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                    *key as u32,
                ) != 0
            })
            .map_or("", |(_, name)| name)
        } else {
            ""
        };
        let mut extra = vec![];
        if session && installed && bind {
            for (i, (mods, key, _)) in SHELL_KEYS.into_iter().enumerate() {
                let id = EXTRA + i as i32;
                if unsafe { RegisterHotKey(h, id, mods | MOD_NOREPEAT, key as u32) } != 0 {
                    extra.push(id)
                }
            }
            crate::log(&format!("Reserved shell shortcut IDs {extra:?}"));
        }
        let mut host = Self {
            handle,
            display,
            routed: installed,
            hotkey,
            reserved: false,
            extra,
            session,
            shared,
            hidden_by_app: false,
            last_shape: None,
            room: crate::PANEL_ROOM,
            bar_h: crate::bar_h(),
        };
        if floating {
            if !session && !shared && installed {
                let mut data = host.data();
                host.reserved = unsafe { SHAppBarMessage(ABM_NEW, &mut data) != 0 };
            }
            host.reposition();
        }
        if background {
            bottom(handle, virtual_screen());
        }
        host
    }
    fn data(&self) -> APPBARDATA {
        APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.handle as HWND,
            uCallbackMessage: APPBAR_CALLBACK,
            uEdge: ABE_BOTTOM,
            rc: primary(),
            ..Default::default()
        }
    }
    pub fn check(&mut self, bar: bool, background: bool) {
        if ADJUST.swap(false, Ordering::Relaxed) {
            if bar {
                self.reposition()
            }
            if background {
                bottom(self.handle, virtual_screen())
            }
        }
    }
    pub fn install_win_key(&self) -> Result<crate::win_key::WinKey, String> {
        if !self.routed {
            return Err("ShellWiz could not receive the Windows key.".into());
        }
        crate::win_key::WinKey::install(self.handle)
    }
    pub fn location(&self) -> (RECT, isize) {
        self.display.as_ref().map_or_else(
            || (primary(), crate::current::explorer_bar()),
            |display| (display.bounds, display.tray),
        )
    }
    pub fn set_display(&mut self, display: crate::displays::Display) {
        let changed = self.display.as_ref().is_none_or(|old| {
            let a = old.bounds;
            let b = display.bounds;
            old.dpi != display.dpi
                || old.tray != display.tray
                || [a.left, a.top, a.right, a.bottom] != [b.left, b.top, b.right, b.bottom]
        });
        self.display = Some(display);
        if changed {
            self.reposition()
        }
    }
    /// How much room panels need above the bar. The launcher needs all of it.
    pub fn make_room(&mut self, room: f32) {
        if self.room != room {
            self.room = room;
            self.reposition();
        }
    }
    pub fn conceal(&mut self, hidden: bool) {
        self.hidden_by_app = hidden;
    }
    /// Do not lease a Windows taskbar until we have placed and shaped our
    /// window on this monitor. A deliberately empty fullscreen region is OK.
    /// Where the window stands, in pixels of the whole desktop, and how many of
    /// them a point has.
    pub fn stands(&self, scale: f32) -> (egui::Pos2, f32) {
        let area = positioned(self.handle);
        (egui::pos2(area.left as f32, area.top as f32), scale)
    }

    pub fn placed(&self) -> bool {
        let screen = self.location().0;
        let window = positioned(self.handle);
        self.last_shape.is_some()
            && window.bottom == screen.bottom
            && window.left == screen.left
            && window.right == screen.right
            && window.bottom > window.top
    }
    // Read coordinates without capture even when egui loses track of the
    // mouse in the narrow gap between the taskbar and its preview.
    pub fn pointer(&self, scale: f32) -> Option<egui::Pos2> {
        let mut point = POINT::default();
        let hwnd = self.handle as HWND;
        if unsafe {
            GetCursorPos(&mut point) == 0
                || WindowFromPoint(point) != hwnd
                || ScreenToClient(hwnd, &mut point) == 0
        } {
            return None;
        }
        Some(egui::pos2(point.x as f32 / scale, point.y as f32 / scale))
    }
    pub fn covering(&self, tray: isize) -> bool {
        // Walk from this monitor's Explorer tray towards the front of the z order.
        let mut cur = tray as HWND;
        for _ in 0..512 {
            cur = unsafe { GetWindow(cur, GW_HWNDPREV) };
            if cur.is_null() {
                break;
            }
            if cur as isize == self.handle {
                return true;
            }
        }
        false
    }
    pub fn raise_without_focus(&self) {
        unsafe {
            SetWindowPos(
                self.handle as HWND,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
    fn reposition(&mut self) {
        self.bar_h = crate::bar_h();
        let px = self
            .display
            .as_ref()
            .map_or_else(dpi, |display| display.dpi as f32 / 96.);
        let height = (crate::bar_h() * px).round() as i32;
        let mut r = if self.session || self.shared {
            self.display
                .as_ref()
                .map_or_else(primary, |display| display.bounds)
        } else {
            work()
        };
        if self.reserved {
            let mut data = self.data();
            data.rc.top = data.rc.bottom - height;
            unsafe {
                SHAppBarMessage(ABM_QUERYPOS, &mut data);
            }
            data.rc.top = data.rc.bottom - height;
            unsafe {
                SHAppBarMessage(ABM_SETPOS, &mut data);
            }
            r = data.rc;
        }
        // An appbar reservation is a narrow strip. Its menu extends above
        // that strip, whereas a shared bar is bounded by the whole monitor.
        let available = if self.reserved {
            primary().bottom
        } else {
            r.bottom - r.top
        };
        let win_h = bar_window_height(self.room, px, available);
        let z = if FULLSCREEN.load(Ordering::Relaxed) {
            HWND_BOTTOM
        } else {
            HWND_TOPMOST
        };
        unsafe {
            SetWindowPos(
                self.handle as HWND,
                z,
                r.left,
                r.bottom - win_h,
                r.right - r.left,
                win_h,
                SWP_NOACTIVATE,
            );
        }
        self.last_shape = None;
    }
    // An Explorer-free desktop may have no reserved work area. Never change
    // SPI_SETWORKAREA for the user's other desktops. Yield to covering apps,
    // with an edge reveal on each bar's own display.
    pub fn yield_to_app(&mut self, panel: Panel, active: Option<isize>, px: f32) {
        let hidden = panel == Panel::Closed
            && active.is_some_and(|id| {
                let screen = self.location().0;
                let height = (crate::bar_h() * px).round() as i32;
                let mut cursor = POINT::default();
                let pointer = (unsafe { GetCursorPos(&mut cursor) } != 0).then_some(cursor);
                should_hide_for_app(screen, positioned(id), height, pointer, self.hidden_by_app)
            });
        if hidden != self.hidden_by_app {
            self.last_shape = None;
            self.hidden_by_app = hidden;
        }
    }

    pub fn shape(
        &mut self,
        panel: Panel,
        popup: egui::Rect,
        px: f32,
        extra: impl IntoIterator<Item = egui::Rect>,
    ) {
        if self.bar_h != crate::bar_h() {
            self.reposition();
        }
        let (w, h) = dim(self.handle);
        if w < 1 || h < 1 {
            return;
        }
        let top = if self.hidden_by_app && panel == Panel::Closed {
            h
        } else {
            h - (crate::bar_h() * px).round() as i32
        };
        let pixels = |r: egui::Rect| {
            [r.left(), r.top(), r.right(), r.bottom()].map(|v| (v * px).round() as i32)
        };
        let shape = Shape {
            bar: [0, top, w, h],
            menu: (panel != Panel::Closed).then(|| pixels(popup)),
            extra: extra.into_iter().filter(|_| top < h).map(pixels).collect(),
        };
        if self.last_shape.as_ref() == Some(&shape) {
            return;
        }
        unsafe {
            let region = CreateRectRgn(0, top, w, h);
            if region.is_null() {
                return;
            }
            let parts = shape
                .menu
                .into_iter()
                .map(|r| (r, 24.0))
                .chain(shape.extra.iter().map(|&r| (r, 10.0)));
            for ([x, y, right, bottom], diameter) in parts {
                let radius = (diameter * px) as i32;
                let part = CreateRoundRectRgn(x, y, right + 1, bottom + 1, radius, radius);
                if !part.is_null() {
                    CombineRgn(region, region, part, RGN_OR);
                    DeleteObject(part);
                }
            }
            // Ownership transfers to USER32 only on success.
            if SetWindowRgn(self.handle as HWND, region, 1) == 0 {
                DeleteObject(region);
            } else {
                self.last_shape = Some(shape)
            }
        }
    }
}
fn bar_window_height(room: f32, px: f32, available: i32) -> i32 {
    (((room + crate::bar_h()) * px).round() as i32).min(available.max(1))
}

fn should_hide_for_app(
    screen: RECT,
    app: RECT,
    bar_height: i32,
    pointer: Option<POINT>,
    hidden: bool,
) -> bool {
    // A standard maximized window's invisible resize border extends beyond
    // its visible bounds. Only yield when real content can cover the strip.
    let covers = app.left <= screen.left
        && app.top <= screen.top
        && app.right >= screen.right
        && app.bottom > screen.bottom - bar_height / 2;
    let reveal_height = if hidden { 3 } else { bar_height };
    let reveal = pointer.is_some_and(|p| {
        p.x >= screen.left
            && p.x < screen.right
            && p.y >= screen.bottom - reveal_height
            && p.y < screen.bottom
    });
    covers && !reveal
}

impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            if self.shared {
                RemovePropW(self.handle as HWND, SHARED_BAR);
            }
            if self.reserved {
                SHAppBarMessage(ABM_REMOVE, &mut self.data());
                self.reserved = false;
            }
            for id in self.extra.drain(..) {
                UnregisterHotKey(self.handle as HWND, id);
            }
            if !self.hotkey.is_empty() {
                UnregisterHotKey(self.handle as HWND, SHORTCUT);
            }
            RemoveWindowSubclass(self.handle as HWND, Some(route), 123);
        }
    }
}

/// A Win key tap should open Start in our desktop. On an alternate Win32
/// desktop Explorer may have reserved the standard hotkeys in the same login
/// session. Check just the desktop shortcuts in that case, without hooks,
/// input suppression or any text capture.
#[derive(Default)]
struct WinTap {
    previous: bool,
    used: bool,
    started: u32,
}
impl WinTap {
    fn step(&mut self, win: bool, event: u32, chord: Option<i32>, modified: bool) -> Option<i32> {
        if !win {
            let tapped =
                self.previous && !self.used && !modified && event.wrapping_sub(self.started) < 750;
            *self = Self::default();
            return tapped.then_some(1);
        }
        if !self.previous {
            self.started = event
        }
        self.previous = true;
        if !self.used
            && !modified
            && let Some(command) = chord
        {
            self.used = true;
            return Some(command);
        }
        if modified || event != self.started {
            self.used = true
        }
        None
    }
}
pub fn monitor_shortcuts(ctx: &egui::Context, host: &Host) {
    let ctx = ctx.clone();
    let reserved = host.extra.clone();
    let hwnd = host.handle;
    std::thread::spawn(move || {
        let mut tap = WinTap::default();
        let held = |key: u16| unsafe { GetAsyncKeyState(key as i32) < 0 };
        loop {
            if !alive(hwnd, std::process::id()) {
                break;
            }
            // Windows supplies no key state while this desktop is not active.
            let win = held(VK_LWIN) || held(VK_RWIN);
            if win || tap.previous {
                let mut stamp = LASTINPUTINFO {
                    cbSize: size_of::<LASTINPUTINFO>() as u32,
                    dwTime: 0,
                };
                unsafe {
                    GetLastInputInfo(&mut stamp);
                }
                let chord = if win {
                    SHELL_KEYS
                        .iter()
                        .enumerate()
                        .find(|(_, (modifier, key, _))| *modifier == MOD_WIN && held(*key))
                        .map(|(i, (_, _, cmd))| {
                            if reserved.contains(&(EXTRA + i as i32)) {
                                0
                            } else {
                                *cmd
                            }
                        })
                } else {
                    None
                };
                if let Some(cmd) = tap.step(
                    win,
                    stamp.dwTime,
                    chord,
                    held(VK_CONTROL) || held(VK_MENU) || held(VK_SHIFT),
                ) && cmd > 0
                {
                    PENDING.store(cmd, Ordering::Release);
                    ctx.request_repaint();
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(if win { 12 } else { 30 }));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_height_is_independent_of_monitor_origin() {
        for (top, bottom, scale, height) in [
            (-1200, 0, 1.5, 1020),
            (-243, 1677, 1., 680),
            (200, 800, 1.25, 600),
        ] {
            assert_eq!(
                bar_window_height(crate::PANEL_ROOM, scale, bottom - top),
                height
            );
        }
    }
    #[test]
    fn full_screen_yields_to_the_bottom_edge_but_normal_maximize_keeps_the_bar() {
        let screen = RECT {
            left: 0,
            top: 0,
            right: 2560,
            bottom: 1440,
        };
        let maximized = RECT {
            left: -8,
            top: -8,
            right: 2568,
            bottom: 1400,
        };
        assert!(!should_hide_for_app(screen, maximized, 48, None, false));
        assert!(should_hide_for_app(screen, screen, 48, None, false));
        assert!(!should_hide_for_app(
            screen,
            screen,
            48,
            Some(POINT { x: 12, y: 1439 }),
            true
        ));
        assert!(should_hide_for_app(
            screen,
            screen,
            48,
            Some(POINT { x: 12, y: 1410 }),
            true
        ));
        assert!(!should_hide_for_app(
            screen,
            screen,
            48,
            Some(POINT { x: 12, y: 1410 }),
            false
        ));
        assert!(should_hide_for_app(
            screen,
            screen,
            48,
            Some(POINT { x: -1, y: 1439 }),
            true
        ));
    }
    #[test]
    fn tooltip_region_tracks_the_visible_frame_and_clears_immediately() {
        let ctx = egui::Context::default();
        for show in [false, true, true, false] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(820., 615.),
                )),
                ..Default::default()
            };
            let _ = ctx.run_ui(input, |ui| {
                if show {
                    let response = ui.button("Status");
                    egui::Tooltip::for_widget(&response).show(|ui| ui.label("Network and sound"));
                }
                assert_eq!(tooltip_bounds(ui.ctx()).is_some(), show);
            });
        }
    }

    #[test]
    fn win_tap_ignores_chords_and_modifiers() {
        let mut tap = WinTap::default();
        assert_eq!(tap.step(true, 10, None, false), None);
        assert_eq!(tap.step(false, 180, None, false), Some(1));
        assert_eq!(tap.step(true, 201, None, false), None);
        assert_eq!(tap.step(true, 230, Some(3), false), Some(3));
        assert_eq!(tap.step(true, 230, Some(3), false), None);
        assert_eq!(tap.step(false, 240, None, false), None);
        assert_eq!(tap.step(true, 302, None, true), None);
        assert_eq!(tap.step(false, 430, None, false), None);
        assert_eq!(tap.step(true, 600, None, false), None);
        assert_eq!(tap.step(true, 680, None, false), None);
        assert_eq!(tap.step(false, 705, None, false), None);
    }
}
