//! A desktop-local bare Windows key shortcut for the shared taskbar.

use std::cell::RefCell;
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::StationsAndDesktops::{GetThreadDesktop, SetThreadDesktop};
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
    VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetWindowThreadProcessId, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN,
    LLKHF_INJECTED, LLKHF_LOWER_IL_INJECTED, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx,
    PM_NOREMOVE, PM_REMOVE, PeekMessageW, PostMessageW, PostThreadMessageW, QS_ALLINPUT,
    SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT,
    WM_SYSKEYDOWN, WM_SYSKEYUP,
};

// An unassigned virtual key in the documented SendInput range. The goal is
// to make the sequence non-bare without generating another Windows shortcut.
const MASK_KEY: u16 = 0xE8;
const MASK_MARKER: usize = 0x5749_5A53;

pub struct WinKey {
    thread_id: u32,
    stopping: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl WinKey {
    pub fn install(hwnd: isize) -> Result<Self, String> {
        let owner = WindowOwner::capture(hwnd)?;
        let desktop = unsafe { GetThreadDesktop(owner.thread_id) };
        if desktop.is_null() {
            return Err(last_error("Getting the ShellWiz taskbar desktop"));
        }

        let desktop = desktop as usize;
        let (ready, result) = mpsc::sync_channel(1);
        let stopping = Arc::new(AtomicBool::new(false));
        let worker_stopping = Arc::clone(&stopping);
        let worker = thread::Builder::new()
            .name("ShellWiz Windows key".into())
            .spawn(move || {
                if unsafe { SetThreadDesktop(desktop as _) } == 0 {
                    let _ = ready.send(Err(last_error(
                        "Attaching the Windows key hook to the taskbar desktop",
                    )));
                    return;
                }
                hook_thread(owner, worker_stopping, ready);
            })
            .map_err(|error| format!("Starting the Windows key worker: {error}"))?;

        match result.recv_timeout(Duration::from_secs(2)) {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                stopping,
                worker: Some(worker),
            }),
            Ok(Err(error)) => Err(error),
            Err(error) => {
                stopping.store(true, Ordering::Release);
                Err(format!("Starting the Windows key worker: {error}"))
            }
        }
    }
}

impl Drop for WinKey {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        // The worker also polls the stop bit, so a failed post cannot keep
        // the hook installed or make Drop wait for a missed wake.
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

pub(crate) fn post_start(hwnd: isize) -> bool {
    unsafe { PostMessageW(hwnd as HWND, crate::native::WIN_START, 0, 0) != 0 }
}

#[derive(Clone, Copy)]
struct WindowOwner {
    hwnd: isize,
    process_id: u32,
    thread_id: u32,
}

impl WindowOwner {
    fn capture(hwnd: isize) -> Result<Self, String> {
        let mut process_id = 0;
        let thread_id = unsafe { GetWindowThreadProcessId(hwnd as HWND, &mut process_id) };
        if thread_id == 0 || process_id != unsafe { GetCurrentProcessId() } {
            return Err(
                "The Windows key shortcut requires an owned ShellWiz taskbar window.".into(),
            );
        }
        Ok(Self {
            hwnd,
            process_id,
            thread_id,
        })
    }

    fn alive(self) -> bool {
        let mut process_id = 0;
        let thread_id = unsafe { GetWindowThreadProcessId(self.hwnd as HWND, &mut process_id) };
        thread_id == self.thread_id && process_id == self.process_id
    }
}

struct Hook(HHOOK);

impl Drop for Hook {
    fn drop(&mut self) {
        unsafe { UnhookWindowsHookEx(self.0) };
    }
}

struct HookState {
    owner: WindowOwner,
    stopping: Arc<AtomicBool>,
    tap: Tap,
}

thread_local! {
    static STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

fn hook_thread(
    owner: WindowOwner,
    stopping: Arc<AtomicBool>,
    ready: SyncSender<Result<u32, String>>,
) {
    let mut message = MSG::default();
    unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_NOREMOVE) };
    if stopping.load(Ordering::Acquire) || !owner.alive() {
        let _ = ready.send(Err(
            "The ShellWiz taskbar closed before the Windows key hook started.".into(),
        ));
        return;
    }

    let module = unsafe { GetModuleHandleW(null()) };
    if module.is_null() {
        let _ = ready.send(Err(last_error("Getting the Windows key hook module")));
        return;
    }
    let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0) };
    if hook.is_null() {
        let _ = ready.send(Err(last_error("Installing the Windows key shortcut")));
        return;
    }
    let _hook = Hook(hook);
    STATE.with(|slot| {
        *slot.borrow_mut() = Some(HookState {
            owner,
            stopping: Arc::clone(&stopping),
            tap: Tap::default(),
        });
    });

    if ready.send(Ok(unsafe { GetCurrentThreadId() })).is_ok() {
        'messages: while !stopping.load(Ordering::Acquire) && owner.alive() {
            match unsafe {
                MsgWaitForMultipleObjectsEx(0, null(), 250, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
            } {
                WAIT_OBJECT_0 => {
                    while !stopping.load(Ordering::Acquire)
                        && unsafe { PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) } != 0
                    {
                        if message.message == WM_QUIT {
                            break 'messages;
                        }
                    }
                }
                WAIT_TIMEOUT => {}
                _ => break,
            }
        }
    }
    STATE.with(|slot| *slot.borrow_mut() = None);
}

unsafe extern "system" fn keyboard(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code != HC_ACTION as i32 || data == 0 {
        return unsafe { CallNextHookEx(null_mut(), code, message, data) };
    }
    let released = match message as u32 {
        WM_KEYDOWN | WM_SYSKEYDOWN => false,
        WM_KEYUP | WM_SYSKEYUP => true,
        _ => return unsafe { CallNextHookEx(null_mut(), code, message, data) },
    };

    let event = unsafe { &*(data as *const KBDLLHOOKSTRUCT) };
    let origin = input_origin(event.vkCode, event.flags, event.dwExtraInfo);
    if origin == InputOrigin::OwnMask {
        return unsafe { CallNextHookEx(null_mut(), code, message, data) };
    }

    let owner = STATE.with(|slot| {
        let mut slot = slot.try_borrow_mut().ok()?;
        let state = slot.as_mut()?;
        if state.stopping.load(Ordering::Acquire) {
            return None;
        }
        let Some(key) = WindowsKey::from_virtual_key(event.vkCode) else {
            state.tap.mark_combination();
            return None;
        };
        if origin == InputOrigin::LowerIntegrity {
            state.tap.mark_combination();
            return None;
        }
        let modified = event.flags & LLKHF_ALTDOWN != 0
            || [VK_CONTROL, VK_SHIFT, VK_MENU].into_iter().any(held)
            || held(key.other().virtual_key());
        if !released {
            state.tap.press(key, held(key.virtual_key()), modified);
            return None;
        }
        state.tap.release(key, modified).then_some(state.owner)
    });

    // SendInput can enter a hook again. Release the thread-local borrow
    // before submitting the tagged input. The original Win key is always
    // forwarded, including if UIPI, another hook, or shutdown blocks masking.
    let target = owner.filter(|owner| owner.alive() && mask_menu());
    let result = unsafe { CallNextHookEx(null_mut(), code, message, data) };
    if let Some(owner) = target
        && result == 0
    {
        post_start(owner.hwnd);
    }
    result
}

fn held(virtual_key: u16) -> bool {
    unsafe { GetAsyncKeyState(i32::from(virtual_key)) < 0 }
}

fn mask_menu() -> bool {
    fn mask_event(flags: u32) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: MASK_KEY,
                    dwFlags: flags,
                    dwExtraInfo: MASK_MARKER,
                    ..Default::default()
                },
            },
        }
    }

    let events = [mask_event(0), mask_event(KEYEVENTF_KEYUP)];
    let size = size_of::<INPUT>() as i32;
    match unsafe { SendInput(events.len() as u32, events.as_ptr(), size) } {
        2 => true,
        1 => {
            // Best effort to clear the neutral key if Windows accepted only
            // its down event. Never replay or suppress a physical Win release.
            unsafe { SendInput(1, &events[1], size) };
            false
        }
        _ => false,
    }
}

#[derive(Debug, Eq, PartialEq)]
enum InputOrigin {
    Accepted,
    OwnMask,
    LowerIntegrity,
}

fn input_origin(key: u32, flags: u32, marker: usize) -> InputOrigin {
    if key == u32::from(MASK_KEY) && flags & LLKHF_INJECTED != 0 && marker == MASK_MARKER {
        InputOrigin::OwnMask
    } else if flags & LLKHF_LOWER_IL_INJECTED != 0 {
        InputOrigin::LowerIntegrity
    } else {
        InputOrigin::Accepted
    }
}

#[derive(Clone, Copy)]
enum WindowsKey {
    Left,
    Right,
}

impl WindowsKey {
    fn from_virtual_key(key: u32) -> Option<Self> {
        match key as u16 {
            VK_LWIN => Some(Self::Left),
            VK_RWIN => Some(Self::Right),
            _ => None,
        }
    }

    fn virtual_key(self) -> u16 {
        match self {
            Self::Left => VK_LWIN,
            Self::Right => VK_RWIN,
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    fn bit(self) -> u8 {
        match self {
            Self::Left => 1,
            Self::Right => 2,
        }
    }
}

#[derive(Default)]
struct Tap {
    pressed: u8,
    bare: bool,
}

impl Tap {
    fn press(&mut self, key: WindowsKey, already_held: bool, modified: bool) {
        let bit = key.bit();
        if already_held {
            if self.pressed & bit == 0 || modified {
                self.bare = false;
            }
        } else if self.pressed & key.other().bit() != 0 && modified {
            self.bare = false;
        } else {
            // Resynchronize after a release lost during a lock or desktop
            // change. The new physical down is distinct from auto-repeat.
            self.pressed = 0;
            self.bare = !modified;
        }
        self.pressed |= bit;
    }

    fn release(&mut self, key: WindowsKey, modified: bool) -> bool {
        let bit = key.bit();
        let fire = self.bare && self.pressed == bit && !modified;
        self.pressed &= !bit;
        self.bare = false;
        fire
    }

    fn mark_combination(&mut self) {
        self.bare = false;
    }
}

fn last_error(action: &str) -> String {
    format!("{action}: {}", io::Error::last_os_error())
}

#[cfg(test)]
mod tests {
    use super::*;
    use WindowsKey::{Left, Right};

    #[test]
    fn bare_taps_fire_once_for_either_win_key() {
        for key in [Left, Right] {
            let mut tap = Tap::default();
            assert!(!tap.release(key, false));
            tap.press(key, false, false);
            tap.press(key, true, false);
            assert!(tap.release(key, false));
            assert!(!tap.release(key, false));
        }
    }

    #[test]
    fn a_chord_stays_disarmed_through_repeat_and_release() {
        let mut tap = Tap::default();
        tap.press(Left, false, false);
        tap.mark_combination();
        tap.press(Left, true, false);
        assert!(!tap.release(Left, false));
        tap.press(Right, false, true);
        assert!(!tap.release(Right, false));
        tap.press(Right, false, false);
        assert!(!tap.release(Right, true));
    }

    #[test]
    fn overlapping_win_keys_do_not_fire() {
        let mut tap = Tap::default();
        tap.press(Left, false, false);
        tap.press(Right, false, true);
        assert!(!tap.release(Left, true));
        assert!(!tap.release(Right, false));
    }

    #[test]
    fn ignores_repeats_started_before_installation_and_recovers_from_a_missed_release() {
        let mut tap = Tap::default();
        tap.press(Left, true, false);
        assert!(!tap.release(Left, false));
        tap.press(Left, false, false);
        tap.mark_combination();
        tap.press(Left, false, false);
        assert!(tap.release(Left, false));
    }

    #[test]
    fn only_own_mask_is_ignored_and_lower_integrity_cannot_trigger_start() {
        assert_eq!(
            input_origin(u32::from(MASK_KEY), 0, MASK_MARKER),
            InputOrigin::Accepted
        );
        assert_eq!(
            input_origin(u32::from(VK_LWIN), LLKHF_INJECTED, 1),
            InputOrigin::Accepted
        );
        assert_eq!(
            input_origin(u32::from(MASK_KEY), LLKHF_INJECTED, MASK_MARKER),
            InputOrigin::OwnMask
        );
        assert_eq!(
            input_origin(
                u32::from(VK_LWIN),
                LLKHF_INJECTED | LLKHF_LOWER_IL_INJECTED,
                1
            ),
            InputOrigin::LowerIntegrity
        );
    }
}
