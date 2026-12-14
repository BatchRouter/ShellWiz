//! Integration with Explorer on the existing input desktop. Never hide,
//! terminate, reparent or change the Windows taskbar and other people's windows.
use std::{
    mem::size_of,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    System::Threading::{CreateMutexW, MUTEX_MODIFY_STATE, OpenMutexW},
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
    reveal: Option<Instant>,
    notify: Option<Instant>,
    yielded: bool,
    last_raise: Option<Instant>,
}
impl Desktop {
    pub fn show_tray(&mut self) {
        self.reveal = Some(Instant::now() + Duration::from_secs(8));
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
        let tray = explorer_bar();
        let hidden = closed && (keys_only || self.reveal.is_some_and(|t| now < t));
        if !closed {
            self.reveal = None;
        }
        if hidden != self.yielded {
            self.yielded = hidden;
            self.last_raise = None;
        }
        host.conceal(hidden);
        // Keep Explorer's reservation and its notification area intact. Yield
        // while the user is interacting with a native flyout, menu or game.
        if !hidden
            && self
                .last_raise
                .is_none_or(|t| now.duration_since(t) > Duration::from_millis(480))
        {
            self.last_raise = Some(now);
            let fg = crate::tasks::foreground();
            if fg == tray && tray != 0 {
                return Ok(());
            }
            if closed && fg != 0 && fg != host.handle && fg != crate::native::shell_window() {
                let r = crate::native::positioned(fg);
                let d = crate::native::primary();
                if r.left <= d.left && r.right >= d.right && r.top <= d.top && r.bottom >= d.bottom
                {
                    host.conceal(true);
                    self.yielded = true;
                    self.last_raise = None;
                    return Ok(());
                }
            }
            if tray != 0 && !host.covering(tray) && closed {
                host.raise_without_focus();
            }
        }
        Ok(())
    }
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
