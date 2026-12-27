//! Reversible per-display Explorer taskbar visibility, owned by a helper process.

use crate::{native, session, snap_pref};
use std::{
    ffi::OsString,
    io,
    mem::size_of,
    os::windows::{ffi::OsStringExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr::{null, null_mut},
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, HANDLE, HWND, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT},
        Graphics::Gdi::{
            GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow,
        },
        System::{
            SystemInformation::{GetSystemWindowsDirectoryW, GetTickCount64},
            Threading::{
                CREATE_NO_WINDOW, CreateMutexW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, ReleaseMutex, WaitForSingleObject,
            },
        },
        UI::WindowsAndMessaging::{
            FindWindowExW, GA_ROOT, GetAncestor, GetClassNameW, GetPropW, GetShellWindow,
            GetWindowThreadProcessId, IsWindowVisible, MONITORINFOF_PRIMARY, RemovePropW,
            SWP_ASYNCWINDOWPOS, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
            SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetPropW, SetWindowPos,
        },
    },
    core::{PCWSTR, w},
};

const TOKEN: PCWSTR = w!("ShellWiz.TrayGuard.Token.1");
const LEASE: PCWSTR = w!("ShellWiz.TrayGuard.Lease.1");
const OWNED: PCWSTR = w!("ShellWiz.TrayGuard.Owned.1");
const RECOVERY_TRAY: PCWSTR = w!("ShellWiz.TrayGuard.RecoveryTray.1");
const RECOVERY_BAR: PCWSTR = w!("ShellWiz.TrayGuard.RecoveryBar.1");
const POLL: Duration = Duration::from_millis(60);
const PENDING_RESTORE: Duration = Duration::from_millis(180);
const EXIT_RESTORE: Duration = Duration::from_millis(900);
const LEASE_MS: usize = 1_500;
static NEXT_TOKEN: AtomicUsize = AtomicUsize::new(1);

/// A lease from the positioned bar's UI loop. The other process owns restoration.
pub struct Guard {
    parent: ParentWindow,
    process: Child,
}

impl Guard {
    pub fn start(hwnd: isize) -> Result<Self, String> {
        let window = Window::top_level(hwnd as HWND)
            .filter(|window| window.pid == std::process::id() && native::shared_bar(hwnd))
            .ok_or("The taskbar guard requires its ShellWiz taskbar window.")?;
        if unsafe { !GetPropW(window.hwnd, TOKEN).is_null() } {
            return Err("This ShellWiz taskbar already has a guard.".into());
        }
        let exe = std::env::current_exe().map_err(|error| format!("Finding ShellWiz: {error}"))?;
        let token = NEXT_TOKEN.fetch_add(1, Ordering::Relaxed);
        let parent = ParentWindow { window, token };
        set_property(window.hwnd, TOKEN, token)?;
        let process = Command::new(exe)
            .arg("--tray-guard")
            .arg(window.pid.to_string())
            .arg(hwnd.to_string())
            .arg(token.to_string())
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match process {
            Ok(process) => Ok(Self { parent, process }),
            Err(error) => {
                parent.clear();
                Err(format!("Starting the Windows taskbar guard: {error}"))
            }
        }
    }

    /// Call on every UI frame, with `false` during native taskbar handoffs.
    pub fn update(&mut self, replacing: bool) -> Result<(), String> {
        if self
            .process
            .try_wait()
            .map_err(|error| error.to_string())?
            .is_some()
        {
            self.parent.recover()?;
            return Err("The Windows taskbar guard exited. Check the ShellWiz log.".into());
        }
        if !self.parent.valid() {
            return Err("The ShellWiz taskbar window is no longer available.".into());
        }
        set_property(
            self.parent.window.hwnd,
            LEASE,
            lease_value(tick(), replacing),
        )
    }

    /// True after the helper observes that its Explorer taskbar hide took effect.
    pub fn owns_tray(&self) -> bool {
        self.parent.valid()
            && unsafe { GetPropW(self.parent.window.hwnd, OWNED) as usize == self.parent.token }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if matches!(self.process.try_wait(), Ok(Some(_)))
            && let Err(error) = self.parent.recover()
        {
            crate::log(&error);
        }
        self.parent.clear();
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Window {
    hwnd: HWND,
    pid: u32,
    thread: u32,
}

impl Window {
    fn top_level(hwnd: HWND) -> Option<Self> {
        if hwnd.is_null() || unsafe { GetAncestor(hwnd, GA_ROOT) } != hwnd {
            return None;
        }
        let mut pid = 0;
        let thread = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        (pid != 0 && thread != 0).then_some(Self { hwnd, pid, thread })
    }
}

struct ParentWindow {
    window: Window,
    token: usize,
}

impl ParentWindow {
    fn has_token(&self) -> bool {
        Window::top_level(self.window.hwnd) == Some(self.window)
            && unsafe { GetPropW(self.window.hwnd, TOKEN) as usize == self.token }
    }

    fn valid(&self) -> bool {
        self.has_token() && native::shared_bar(self.window.hwnd as isize)
    }

    fn monitor(&self) -> Option<HMONITOR> {
        let hwnd = self.window.hwnd;
        let lease = unsafe { GetPropW(hwnd, LEASE) } as usize;
        (self.valid() && lease_active(tick(), lease) && visible(hwnd))
            .then(|| monitor(hwnd))
            .flatten()
    }

    fn report_owned(&self, owned: bool) {
        if self.valid()
            && (unsafe { GetPropW(self.window.hwnd, OWNED) } as usize == self.token) != owned
        {
            if owned {
                let _ = set_property(self.window.hwnd, OWNED, self.token);
            } else {
                unsafe { RemovePropW(self.window.hwnd, OWNED) };
            }
        }
    }

    fn clear(&self) {
        if self.has_token() {
            unsafe {
                RemovePropW(self.window.hwnd, TOKEN);
                RemovePropW(self.window.hwnd, LEASE);
                RemovePropW(self.window.hwnd, OWNED);
                RemovePropW(self.window.hwnd, RECOVERY_TRAY);
            }
        }
    }

    fn recover(&self) -> Result<(), String> {
        if !self.has_token() {
            return Ok(());
        }
        let bar = self.window.hwnd;
        let hwnd = unsafe { GetPropW(bar, RECOVERY_TRAY) };
        let Some(window) = Window::top_level(hwnd) else {
            return Ok(());
        };
        if unsafe { GetPropW(hwnd, RECOVERY_BAR) } != bar {
            return Ok(());
        }
        let Some(path) = explorer_path() else {
            return Err("Could not verify Explorer for taskbar recovery.".into());
        };
        let Some(process) = explorer_process(window.pid, &path) else {
            return Ok(());
        };
        let _lock =
            TrayLock::acquire(window).ok_or("Could not lock Explorer's taskbar for recovery.")?;
        if process_alive(&process)
            && Window::top_level(hwnd) == Some(window)
            && unsafe { GetPropW(hwnd, RECOVERY_BAR) } == bar
            && (TrayClass::Primary.matches(hwnd) || TrayClass::Secondary.matches(hwnd))
        {
            if !set_visible(hwnd, true) {
                return Err("Could not restore Explorer's taskbar after its guard exited.".into());
            }
            unsafe { RemovePropW(hwnd, RECOVERY_BAR) };
        }
        unsafe { RemovePropW(bar, RECOVERY_TRAY) };
        self.report_owned(false);
        Ok(())
    }
}

fn set_property(hwnd: HWND, name: PCWSTR, value: usize) -> Result<(), String> {
    if unsafe { SetPropW(hwnd, name, value as HANDLE) } == 0 {
        return Err(format!(
            "Updating the taskbar guard: {}",
            io::Error::last_os_error()
        ));
    }
    Ok(())
}

fn tick() -> usize {
    unsafe { GetTickCount64() as usize }
}

// Pack the UI timestamp and requested ownership into one window property, so
// the reader cannot mix the latest heartbeat with the old handoff state.
fn lease_value(now: usize, replacing: bool) -> usize {
    (now & !3) | 2 | usize::from(replacing)
}

fn lease_active(now: usize, value: usize) -> bool {
    value & 3 == 3 && now.wrapping_sub(value & !3) <= LEASE_MS
}

pub fn run_guard() -> Result<(), String> {
    native::init_dpi();
    let mut args = std::env::args().skip(2);
    let pid = args
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|&pid| pid != 0 && pid != std::process::id())
        .ok_or("The taskbar guard requires its ShellWiz parent process ID.")?;
    let window = args
        .next()
        .and_then(|value| value.parse::<isize>().ok())
        .and_then(|hwnd| Window::top_level(hwnd as HWND))
        .filter(|window| window.pid == pid)
        .ok_or("The taskbar guard requires its ShellWiz parent window.")?;
    let token = args
        .next()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|&token| token != 0)
        .ok_or("The taskbar guard requires its lease token.")?;
    if args.next().is_some() {
        return Err("Unexpected taskbar guard argument.".into());
    }

    session::check_watchdog_job()?;
    let process = snap_pref::open_parent(pid)?;
    let parent = ParentWindow { window, token };
    if !parent.valid() {
        return Ok(());
    }

    let explorer_path = explorer_path().ok_or("Could not verify the Windows Explorer path.")?;
    let mut explorer = None;
    let mut claim = None::<Claim>;
    let result = loop {
        match snap_pref::running(&process) {
            Ok(true) if parent.valid() => {}
            Ok(_) => break Ok(()),
            Err(error) => break Err(error),
        }
        let target = parent.monitor().and_then(|monitor| {
            let shell = Window::top_level(unsafe { GetShellWindow() })?;
            if explorer
                .as_ref()
                .is_none_or(|current: &Explorer| !current.is_shell(shell))
            {
                explorer = Explorer::open(shell, &explorer_path);
            }
            explorer.as_ref()?.tray_on(monitor)
        });
        if let Some(held) = &mut claim {
            if held.keep(&parent, target.as_ref()) {
                parent.report_owned(!visible(held.tray.window.hwnd));
            } else {
                parent.report_owned(false);
                if held.restore(Instant::now()) {
                    claim = None;
                }
            }
        } else if let Some(target) = target {
            claim = Claim::hide(target, &parent);
        }
        std::thread::sleep(POLL);
    };

    parent.report_owned(false);
    if let Some(mut claim) = claim {
        let deadline = Instant::now() + EXIT_RESTORE;
        while !claim.restore(Instant::now()) {
            if Instant::now() >= deadline {
                if claim.show_requested.is_none() {
                    claim.recovery.preserve = parent.has_token();
                    return Err(
                        "The Windows taskbar guard could not restore Explorer's taskbar.".into(),
                    );
                }
                // Explorer can finish processing the queued restore after the guard exits.
                break;
            }
            std::thread::sleep(POLL);
        }
    }
    result
}

fn monitor(hwnd: HWND) -> Option<HMONITOR> {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL) };
    (!monitor.is_null()).then_some(monitor)
}

fn visible(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) != 0 }
}

struct KernelHandle(HANDLE);

impl Drop for KernelHandle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

struct Explorer {
    shell: Window,
    process: Rc<KernelHandle>,
}

impl Explorer {
    fn open(shell: Window, expected: &Path) -> Option<Self> {
        let explorer = Self {
            shell,
            process: Rc::new(explorer_process(shell.pid, expected)?),
        };
        explorer.is_shell(shell).then_some(explorer)
    }

    fn is_shell(&self, shell: Window) -> bool {
        self.shell == shell
            && process_alive(&self.process)
            && unsafe { GetShellWindow() == shell.hwnd }
    }

    fn tray_on(&self, display: HMONITOR) -> Option<Tray> {
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(display, &mut info) } == 0 {
            return None;
        }
        let class = if info.dwFlags & MONITORINFOF_PRIMARY != 0 {
            TrayClass::Primary
        } else {
            TrayClass::Secondary
        };
        let mut hwnd = null_mut();
        let mut found = None;
        loop {
            hwnd = unsafe { FindWindowExW(null_mut(), hwnd, class.name(), null()) };
            if hwnd.is_null() {
                return found;
            }
            let Some(window) =
                Window::top_level(hwnd).filter(|window| window.pid == self.shell.pid)
            else {
                continue;
            };
            if monitor(hwnd) != Some(display) || !class.matches(hwnd) {
                continue;
            }
            if found.is_some() {
                // During shell reconfiguration the role can be ambiguous.
                return None;
            }
            found = Some(Tray {
                window,
                class,
                shell: self.shell,
                process: self.process.clone(),
            });
        }
    }
}

fn explorer_path() -> Option<PathBuf> {
    let mut buffer = vec![0; 32_768];
    let length =
        unsafe { GetSystemWindowsDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    (length != 0 && length < buffer.len())
        .then(|| PathBuf::from(OsString::from_wide(&buffer[..length])).join("explorer.exe"))
}

fn explorer_process(pid: u32, expected: &Path) -> Option<KernelHandle> {
    let process = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if process.is_null() {
        return None;
    }
    let process = KernelHandle(process);
    let mut image = vec![0; 32_768];
    let mut len = image.len() as u32;
    if unsafe { QueryFullProcessImageNameW(process.0, 0, image.as_mut_ptr(), &mut len) } == 0 {
        return None;
    }
    let actual = PathBuf::from(OsString::from_wide(&image[..len as usize]));
    actual
        .to_string_lossy()
        .eq_ignore_ascii_case(&expected.to_string_lossy())
        .then_some(process)
}

fn process_alive(process: &KernelHandle) -> bool {
    unsafe { WaitForSingleObject(process.0, 0) == WAIT_TIMEOUT }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TrayClass {
    Primary,
    Secondary,
}

impl TrayClass {
    fn name(self) -> PCWSTR {
        match self {
            Self::Primary => w!("Shell_TrayWnd"),
            Self::Secondary => w!("Shell_SecondaryTrayWnd"),
        }
    }

    fn matches(self, hwnd: HWND) -> bool {
        let expected = match self {
            Self::Primary => "Shell_TrayWnd",
            Self::Secondary => "Shell_SecondaryTrayWnd",
        };
        let mut class = [0; 32];
        let length =
            unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) } as usize;
        class[..length].iter().copied().eq(expected.encode_utf16())
    }
}

struct Tray {
    window: Window,
    class: TrayClass,
    shell: Window,
    process: Rc<KernelHandle>,
}

impl Tray {
    fn valid(&self) -> bool {
        process_alive(&self.process)
            && Window::top_level(self.window.hwnd) == Some(self.window)
            && self.class.matches(self.window.hwnd)
    }

    fn matches_parent(&self, parent: &ParentWindow) -> bool {
        self.valid()
            && parent
                .monitor()
                .is_some_and(|display| monitor(self.window.hwnd) == Some(display))
            && Window::top_level(unsafe { GetShellWindow() }) == Some(self.shell)
    }
}

fn set_visible(hwnd: HWND, show: bool) -> bool {
    let flags = SWP_ASYNCWINDOWPOS
        | SWP_NOACTIVATE
        | SWP_NOZORDER
        | SWP_NOOWNERZORDER
        | SWP_NOMOVE
        | SWP_NOSIZE
        | if show { SWP_SHOWWINDOW } else { SWP_HIDEWINDOW };
    unsafe { SetWindowPos(hwnd, null_mut(), 0, 0, 0, 0, flags) != 0 }
}

/// Whether the mark on Explorer's taskbar is from a bar of ours that is gone.
/// Its guard was ended together with it then.
fn left_behind(tray: HWND) -> bool {
    let bar = unsafe { GetPropW(tray, RECOVERY_BAR) };
    !bar.is_null() && !native::shared_bar(bar as isize)
}

/// Shows every taskbar of Explorer that was left hidden, when no bar runs.
pub fn show_left() -> Result<(), String> {
    for class in [TrayClass::Primary, TrayClass::Secondary] {
        let mut hwnd = null_mut();
        loop {
            hwnd = unsafe { FindWindowExW(null_mut(), hwnd, class.name(), null()) };
            if hwnd.is_null() {
                break;
            }
            let Some(window) = Window::top_level(hwnd).filter(|_| left_behind(hwnd)) else {
                continue;
            };
            let _lock = TrayLock::acquire(window)
                .ok_or("Explorer's taskbar is still being brought back.")?;
            if !set_visible(hwnd, true) {
                return Err("Could not bring back Explorer's taskbar.".into());
            }
            unsafe { RemovePropW(hwnd, RECOVERY_BAR) };
        }
    }
    Ok(())
}

struct TrayLock(KernelHandle);

impl TrayLock {
    fn acquire(window: Window) -> Option<Self> {
        // A monitor handoff can temporarily put two ShellWiz bars on the same display.
        let name = format!(
            r"Local\ShellWiz.TrayGuard.{}.{}",
            window.pid, window.hwnd as usize
        )
        .encode_utf16()
        .chain([0])
        .collect::<Vec<_>>();
        let lock = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if lock.is_null() {
            return None;
        }
        let lock = KernelHandle(lock);
        matches!(
            unsafe { WaitForSingleObject(lock.0, 0) },
            WAIT_OBJECT_0 | WAIT_ABANDONED
        )
        .then(|| Self(lock))
    }
}

impl Drop for TrayLock {
    fn drop(&mut self) {
        unsafe { ReleaseMutex(self.0.0) };
    }
}

struct Claim {
    tray: Tray,
    recovery: Recovery,
    _lock: TrayLock,
    hide_pending: bool,
    show_requested: Option<Instant>,
}

impl Claim {
    fn hide(tray: Tray, parent: &ParentWindow) -> Option<Self> {
        let hwnd = tray.window.hwnd;
        if !visible(hwnd) && !left_behind(hwnd) {
            return None;
        }
        // A guard that still puts the taskbar back holds this.
        let lock = TrayLock::acquire(tray.window)?;
        // One that was left hidden is ours to bring back later.
        let left = left_behind(hwnd);
        if !tray.matches_parent(parent) || !(visible(hwnd) || left) {
            return None;
        }
        if left {
            unsafe { RemovePropW(hwnd, RECOVERY_BAR) };
        }
        let recovery = Recovery::record(&tray, parent)?;
        if !tray.matches_parent(parent) || !(visible(hwnd) || left) || !set_visible(hwnd, false) {
            return None;
        }
        Some(Self {
            tray,
            recovery,
            _lock: lock,
            hide_pending: true,
            show_requested: None,
        })
    }

    fn keep(&mut self, parent: &ParentWindow, target: Option<&Tray>) -> bool {
        if self.show_requested.is_some()
            || !self.recovery.matches_tray()
            || target.is_none_or(|target| {
                target.window != self.tray.window || target.class != self.tray.class
            })
            || !self.tray.matches_parent(parent)
        {
            return false;
        }
        if !visible(self.tray.window.hwnd) {
            self.hide_pending = false;
        } else if !self.hide_pending {
            self.hide_pending = set_visible(self.tray.window.hwnd, false);
        }
        true
    }

    fn restore(&mut self, now: Instant) -> bool {
        if !self.tray.valid() || !self.recovery.matches_tray() {
            return true;
        }
        let visible = visible(self.tray.window.hwnd);
        if let Some(requested) = self.show_requested {
            if !visible {
                self.hide_pending = false;
            }
            return restore_confirmed(visible, self.hide_pending, now - requested);
        }
        if visible && !self.hide_pending {
            return true;
        }
        // Match a pending hide even when Explorer has yet to process it. Both
        // requests are posted to its window thread in order.
        if set_visible(self.tray.window.hwnd, true) {
            self.show_requested = Some(now);
            self.hide_pending &= visible;
        }
        false
    }
}

// The tray marker belongs to this HWND instance and vanishes on destruction.
// The matching bar marker lets a surviving bar undo an interrupted hide.
struct Recovery {
    parent: ParentWindow,
    tray: Window,
    preserve: bool,
}

impl Recovery {
    fn record(tray: &Tray, parent: &ParentWindow) -> Option<Self> {
        let hwnd = tray.window.hwnd;
        let bar = parent.window.hwnd;
        if unsafe { !GetPropW(hwnd, RECOVERY_BAR).is_null() } {
            return None;
        }
        // Publish the candidate first. Recovery requires the marker on both windows.
        set_property(bar, RECOVERY_TRAY, hwnd as usize).ok()?;
        if set_property(hwnd, RECOVERY_BAR, bar as usize).is_err() {
            unsafe { RemovePropW(bar, RECOVERY_TRAY) };
            return None;
        }
        Some(Self {
            parent: ParentWindow {
                window: parent.window,
                token: parent.token,
            },
            tray: tray.window,
            preserve: false,
        })
    }

    fn matches_tray(&self) -> bool {
        Window::top_level(self.tray.hwnd) == Some(self.tray)
            && unsafe { GetPropW(self.tray.hwnd, RECOVERY_BAR) } == self.parent.window.hwnd
    }
}

impl Drop for Recovery {
    fn drop(&mut self) {
        if self.preserve {
            return;
        }
        if self.matches_tray() {
            unsafe { RemovePropW(self.tray.hwnd, RECOVERY_BAR) };
        }
        let bar = self.parent.window.hwnd;
        if self.parent.has_token() && unsafe { GetPropW(bar, RECOVERY_TRAY) } == self.tray.hwnd {
            unsafe { RemovePropW(bar, RECOVERY_TRAY) };
        }
    }
}

fn restore_confirmed(visible: bool, hide_pending: bool, since_request: Duration) -> bool {
    visible && (!hide_pending || since_request >= PENDING_RESTORE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_fresh_replacement_lease_authorizes_hiding() {
        assert!(lease_active(1250, lease_value(1000, true)));
        assert!(!lease_active(1250, lease_value(1000, false)));
        assert!(!lease_active(2501, lease_value(1000, true)));
        assert!(!lease_active(0, 0));
        assert!(lease_active(4, lease_value(usize::MAX - 4, true)));
    }

    #[test]
    fn a_show_request_is_not_proof_that_the_taskbar_is_visible() {
        assert!(!restore_confirmed(false, false, PENDING_RESTORE));
        assert!(restore_confirmed(true, false, Duration::ZERO));
        assert!(!restore_confirmed(true, true, Duration::ZERO));
        assert!(restore_confirmed(true, true, PENDING_RESTORE));
    }

    #[test]
    #[ignore = "requires permission to create a disposable Windows desktop"]
    fn restores_a_marked_window_on_a_non_input_desktop() {
        use windows_sys::Win32::{
            System::{
                LibraryLoader::GetModuleHandleW,
                StationsAndDesktops::{
                    CloseDesktop, CreateDesktopW, DESKTOP_CREATEWINDOW, DESKTOP_READOBJECTS,
                    DESKTOP_WRITEOBJECTS, GetThreadDesktop, HDESK, SetThreadDesktop,
                },
                Threading::GetCurrentThreadId,
            },
            UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, WNDCLASSW,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
            },
        };

        struct DesktopScope {
            desktop: HDESK,
            previous: HDESK,
        }
        impl Drop for DesktopScope {
            fn drop(&mut self) {
                unsafe {
                    SetThreadDesktop(self.previous);
                    CloseDesktop(self.desktop);
                }
            }
        }
        struct Fixture(HWND);
        impl Drop for Fixture {
            fn drop(&mut self) {
                unsafe { DestroyWindow(self.0) };
            }
        }

        let name = format!("ShellWiz.TrayGuardTest.{}", std::process::id())
            .encode_utf16()
            .chain([0])
            .collect::<Vec<_>>();
        let previous = unsafe { GetThreadDesktop(GetCurrentThreadId()) };
        assert!(!previous.is_null());
        let desktop = unsafe {
            CreateDesktopW(
                name.as_ptr(),
                null(),
                null_mut(),
                0,
                DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS,
                null(),
            )
        };
        assert!(!desktop.is_null(), "{}", io::Error::last_os_error());
        let _desktop = DesktopScope { desktop, previous };
        assert_ne!(
            unsafe { SetThreadDesktop(desktop) },
            0,
            "{}",
            io::Error::last_os_error()
        );
        assert_eq!(unsafe { GetThreadDesktop(GetCurrentThreadId()) }, desktop);
        assert_ne!(desktop, previous);

        let class = TrayClass::Primary.name();
        let instance = unsafe { GetModuleHandleW(null()) };
        let registration = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            hInstance: instance,
            lpszClassName: class,
            ..Default::default()
        };
        assert_ne!(unsafe { RegisterClassW(&registration) }, 0);
        let create = || {
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    class,
                    w!("ShellWiz tray fixture"),
                    WS_POPUP | WS_VISIBLE,
                    0,
                    0,
                    100,
                    40,
                    null_mut(),
                    null_mut(),
                    instance,
                    null(),
                )
            };
            assert!(!hwnd.is_null(), "{}", io::Error::last_os_error());
            Fixture(hwnd)
        };
        let bar = create();
        let fixture = create();
        let parent = ParentWindow {
            window: Window::top_level(bar.0).unwrap(),
            token: 1,
        };
        set_property(bar.0, TOKEN, parent.token).unwrap();
        let window = Window::top_level(fixture.0).unwrap();
        assert!(explorer_process(window.pid, &explorer_path().unwrap()).is_none());
        let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, window.pid) };
        assert!(!process.is_null());
        let tray = Tray {
            window,
            class: TrayClass::Primary,
            shell: parent.window,
            process: Rc::new(KernelHandle(process)),
        };
        let _lock = TrayLock::acquire(window).unwrap();
        let recovery = Recovery::record(&tray, &parent).unwrap();
        assert!(Recovery::record(&tray, &parent).is_none());
        assert!(visible(fixture.0));
        assert!(set_visible(fixture.0, false));
        assert!(!visible(fixture.0));
        let mut claim = Claim {
            tray,
            recovery,
            _lock,
            hide_pending: false,
            show_requested: None,
        };
        assert!(!claim.restore(Instant::now()));
        assert!(visible(fixture.0));
        assert!(claim.restore(Instant::now()));
        assert_ne!(
            unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow() },
            fixture.0
        );
        drop(claim);
        assert!(unsafe { GetPropW(fixture.0, RECOVERY_BAR) }.is_null());
        assert!(unsafe { GetPropW(bar.0, RECOVERY_TRAY) }.is_null());
    }
}
