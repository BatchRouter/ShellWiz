//! Waits until the open windows change, so the taskbar follows at once.
use std::{
    cell::Cell,
    ptr::{null, null_mut},
    sync::OnceLock,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DeregisterShellHookWindow, DestroyWindow,
            DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
            PeekMessageW, QS_ALLINPUT, RegisterClassW, RegisterShellHookWindow,
            RegisterWindowMessageW, WNDCLASSW,
        },
    },
    w,
};

/// Changes often come together, such as a new window and its focus.
const SETTLE: Duration = Duration::from_millis(40);

thread_local! {
    static CHANGED: Cell<bool> = const { Cell::new(false) };
}

/// A window nobody sees. Windows tells it about the windows of all apps, in
/// the way it was made for taskbars.
pub struct Changes(HWND);

impl Changes {
    /// Belongs to the thread that calls this.
    pub fn new() -> Self {
        let class = w!("WizTaskbarChanges");
        let window = unsafe {
            let module = GetModuleHandleW(null());
            let registration = WNDCLASSW {
                lpfnWndProc: Some(receive),
                hInstance: module,
                lpszClassName: class,
                ..Default::default()
            };
            // It is there already when another thread has asked before.
            RegisterClassW(&registration);
            CreateWindowExW(
                0,
                class,
                null(),
                0,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                module,
                null(),
            )
        };
        if !window.is_null() {
            unsafe { RegisterShellHookWindow(window) };
        }
        Self(window)
    }

    /// Returns when it is time to look at the windows again.
    pub fn wait(&mut self, session: bool) {
        let limit = Duration::from_millis(if session { 550 } else { 850 });
        if self.0.is_null() {
            return std::thread::sleep(limit);
        }
        let end = Instant::now() + limit;
        loop {
            receive_all();
            if CHANGED.take() {
                std::thread::sleep(SETTLE);
                receive_all();
                CHANGED.set(false);
                return;
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            // One more millisecond, so that it does not wake up just too early.
            let left = left.as_millis() as u32 + 1;
            unsafe {
                MsgWaitForMultipleObjectsEx(0, null(), left, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
            };
        }
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                DeregisterShellHookWindow(self.0);
                DestroyWindow(self.0);
            }
        }
    }
}

fn receive_all() {
    let mut message = MSG::default();
    while unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0 {
        unsafe { DispatchMessageW(&message) };
    }
}

fn shell_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) })
}

unsafe extern "system" fn receive(
    window: HWND,
    message: u32,
    kind: WPARAM,
    data: LPARAM,
) -> LRESULT {
    let shell = shell_message();
    if shell != 0 && message == shell {
        CHANGED.set(true);
        return 0;
    }
    unsafe { DefWindowProcW(window, message, kind, data) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

    #[test]
    fn a_change_ends_the_wait_and_without_one_it_ends_by_itself() {
        let mut changes = Changes::new();
        assert!(!changes.0.is_null());
        unsafe { PostMessageW(changes.0, shell_message(), 1, 0) };
        let start = Instant::now();
        changes.wait(true);
        assert!(start.elapsed() >= SETTLE);
        // Other windows may come and go meanwhile, so only the longest wait is known.
        changes.wait(true);
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
