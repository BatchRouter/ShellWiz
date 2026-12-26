//! The listener on Windows is a small program of its own, as for the Windows
//! key. It only runs while there are codes, and ends with the taskbar.

use super::{
    fill,
    keeper::{Keeper, Stroke},
    rules,
    store::Saved,
};
use std::{
    cell::RefCell,
    io::{Read, Write},
    mem::size_of,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows::Win32::{
    System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx},
    UI::Accessibility::{CUIAutomation, IUIAutomation},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, SYSTEMTIME, WAIT_OBJECT_0, WPARAM},
    System::{
        DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
        LibraryLoader::GetModuleHandleW,
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
        SystemInformation::GetLocalTime,
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    },
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// Marks what we type ourselves.
const OURS: usize = 0x5749_5A43;
const SYNCHRONIZE: u32 = 0x0010_0000;
const UNICODE_TEXT: u32 = 13;
const PASSWORD_STYLE: i32 = 0x20;
/// How long the person gets to let go of Shift.
const LET_GO: Duration = Duration::from_secs(1);

pub struct Listener(std::process::Child);

impl Drop for Listener {
    fn drop(&mut self) {
        // It may have ended by itself.
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Listener {
    pub fn start(saved: &Saved) -> Result<Self, String> {
        let failed = |error: std::io::Error| format!("Starting the short code listener: {error}");
        let mut child = std::env::current_exe()
            .and_then(|exe| {
                std::process::Command::new(exe)
                    .arg("--listen-codes")
                    .arg(std::process::id().to_string())
                    .stdin(std::process::Stdio::piped())
                    .spawn()
            })
            .map_err(failed)?;
        let input = child.stdin.take();
        let sent = serde_json::to_vec(saved)
            .map_err(std::io::Error::other)
            .and_then(|data| input.map_or(Ok(()), |mut input| input.write_all(&data)));
        let listener = Self(child);
        sent.map_err(failed)?;
        Ok(listener)
    }
}

pub fn follow(_: &mut Option<Listener>) {}

pub fn supported() -> bool {
    true
}

pub fn local_now() -> i64 {
    let mut now = SYSTEMTIME::default();
    // SAFETY: it only writes into this value.
    unsafe { GetLocalTime(&mut now) };
    seconds(&now)
}

fn seconds(now: &SYSTEMTIME) -> i64 {
    let day = crate::civil::days(now.wYear.into(), now.wMonth.into(), now.wDay.into());
    let time = [now.wHour, now.wMinute, now.wSecond]
        .into_iter()
        .fold(0, |all, part| all * 60 + i64::from(part));
    day * crate::civil::DAY + time
}

struct Heard {
    keeper: Keeper,
    window: HWND,
    /// A code that the last key completed.
    complete: Option<usize>,
    /// Goes up with every key and click.
    count: u64,
}

impl Heard {
    fn look(&mut self) {
        // SAFETY: it takes nothing.
        let window = unsafe { GetForegroundWindow() };
        if window != self.window {
            self.window = window;
            self.keeper.wipe();
        }
    }
}

thread_local! {
    static HEARD: RefCell<Option<Heard>> = const { RefCell::new(None) };
}

fn heard<T>(act: impl FnOnce(&mut Heard) -> T) -> Option<T> {
    HEARD.with(|slot| slot.try_borrow_mut().ok()?.as_mut().map(act))
}

struct Hook(HHOOK);

impl Drop for Hook {
    fn drop(&mut self) {
        // SAFETY: it is a hook of this thread.
        unsafe { UnhookWindowsHookEx(self.0) };
    }
}

pub fn run_listener() -> Result<(), String> {
    let pid = std::env::args().nth(2).and_then(|pid| pid.parse().ok());
    let pid: u32 = pid.ok_or("Missing taskbar process")?;
    let mut data = Vec::new();
    std::io::stdin()
        .take(4 << 20)
        .read_to_end(&mut data)
        .map_err(|error| format!("Reading the codes: {error}"))?;
    let saved: Saved =
        serde_json::from_slice(&data).map_err(|_| "The codes cannot be understood.".to_owned())?;
    // SAFETY: the handle is closed by the end of this program.
    let parent = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
    if parent.is_null() {
        return Err("The short code listener needs a running taskbar.".into());
    }
    // SAFETY: it prepares this thread once. Without it, only old password
    // fields are known.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // SAFETY: the class and the interface belong together.
    let automation: Option<IUIAutomation> =
        unsafe { CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER) }.ok();
    let codes = saved.codes.iter().map(|one| one.code.as_str());
    HEARD.with(|slot| {
        *slot.borrow_mut() = Some(Heard {
            keeper: Keeper::new(codes),
            window: null_mut(),
            complete: None,
            count: 0,
        });
    });
    // SAFETY: the callbacks are functions of this program, which live as long
    // as the hooks, and this thread takes their messages.
    let (keys, mouse) = unsafe {
        let module = GetModuleHandleW(null());
        (
            Hook(SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard), module, 0)),
            Hook(SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), module, 0)),
        )
    };
    if keys.0.is_null() || mouse.0.is_null() {
        return Err("The short code listener could not be installed.".into());
    }
    loop {
        // It only wakes by itself while something typed is waiting to be wiped.
        let kept = heard(|heard| heard.keeper.expires()).flatten().is_some();
        if pump(parent, if kept { 200 } else { u32::MAX }) {
            break;
        }
        let complete = heard(|heard| {
            heard.keeper.tick(Instant::now());
            heard.look();
            heard.complete.take()
        });
        if let Some(found) = complete.flatten() {
            replace(found, &saved, parent, automation.as_ref());
        }
    }
    // SAFETY: opened above.
    unsafe { CloseHandle(parent) };
    Ok(())
}

/// Waits for keys, not longer than this. Whether the taskbar has ended.
fn pump(parent: HANDLE, wait: u32) -> bool {
    // SAFETY: one handle of ours, and a message of this thread.
    unsafe {
        let woke = MsgWaitForMultipleObjectsEx(1, &parent, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        if woke == WAIT_OBJECT_0 {
            return true;
        }
        let mut message = MSG::default();
        while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {}
    }
    false
}

unsafe extern "system" fn keyboard(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    let down = matches!(message as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    if code == HC_ACTION as i32 && down && data != 0 {
        // SAFETY: Windows gives this kind of value to this kind of hook.
        let event = unsafe { &*(data as *const KBDLLHOOKSTRUCT) };
        if event.dwExtraInfo != OURS {
            heard(|heard| {
                heard.look();
                let stroke = stroke(event, heard.window);
                if stroke != Stroke::Nothing {
                    heard.count += 1;
                    heard.complete = heard.keeper.press(stroke, Instant::now());
                }
            });
        }
    }
    // SAFETY: every key goes on to the app.
    unsafe { CallNextHookEx(null_mut(), code, message, data) }
}

unsafe extern "system" fn mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    let click = matches!(
        message as u32,
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
    );
    if code == HC_ACTION as i32 && click {
        heard(|heard| {
            heard.count += 1;
            heard.complete = None;
            heard.keeper.wipe();
        });
    }
    // SAFETY: every click goes on to the app.
    unsafe { CallNextHookEx(null_mut(), code, message, data) }
}

fn held(key: u16) -> bool {
    // SAFETY: it only asks about a key.
    unsafe { GetAsyncKeyState(i32::from(key)) < 0 }
}

fn stroke(event: &KBDLLHOOKSTRUCT, window: HWND) -> Stroke {
    let key = event.vkCode as u16;
    if matches!(
        key,
        VK_SHIFT | VK_CONTROL | VK_MENU | VK_CAPITAL | VK_NUMLOCK | VK_LWIN | VK_RWIN
    ) || (VK_LSHIFT..=VK_RMENU).contains(&key)
    {
        return Stroke::Nothing;
    }
    let (control, alt) = (held(VK_CONTROL), held(VK_MENU));
    let windows = held(VK_LWIN) || held(VK_RWIN);
    // Control with Alt is Alt Gr, which types.
    let chord = windows || control != alt;
    if key == VK_PACKET {
        let letter = char::from_u32(event.scanCode).filter(|one| !one.is_control());
        return letter.map_or(Stroke::Break, Stroke::Char);
    }
    if key == VK_BACK {
        return if control || alt {
            Stroke::Break
        } else {
            Stroke::Back
        };
    }
    let mut state = [0u8; 256];
    for (key, on) in [
        (VK_SHIFT, held(VK_SHIFT)),
        (VK_CONTROL, control),
        (VK_MENU, alt),
    ] {
        state[usize::from(key)] = if on { 0x80 } else { 0 };
    }
    // SAFETY: these only read the state of the keyboard into buffers of the
    // right size. The last flag but one leaves dead keys as they are.
    let (length, buffer) = unsafe {
        state[usize::from(VK_CAPITAL)] = (GetKeyState(i32::from(VK_CAPITAL)) & 1) as u8;
        let layout = GetKeyboardLayout(GetWindowThreadProcessId(window, null_mut()));
        let mut buffer = [0u16; 8];
        let length = ToUnicodeEx(
            event.vkCode,
            event.scanCode,
            state.as_ptr(),
            buffer.as_mut_ptr(),
            buffer.len() as i32,
            4,
            layout,
        );
        (length, buffer)
    };
    let letter = char::from_u32(buffer[0].into()).filter(|one| !one.is_control());
    match (length, letter) {
        _ if chord => Stroke::Break,
        (-1, Some(mark)) => dead(mark),
        (1, Some(letter)) => Stroke::Char(letter),
        _ => Stroke::Break,
    }
}

fn dead(mark: char) -> Stroke {
    match mark {
        '´' | '`' | '^' | '¨' | '~' | '°' => Stroke::Dead(mark),
        // What these make cannot be told from here.
        _ => Stroke::Compose,
    }
}

/// The program of a window, without its folders.
fn program(window: HWND) -> (String, u32) {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    let mut pid = 0;
    // SAFETY: the buffer has the length that is said, and the handle is closed.
    let thread = unsafe {
        let thread = GetWindowThreadProcessId(window, &mut pid);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null()
            || QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut length) == 0
        {
            length = 0;
        }
        if !process.is_null() {
            CloseHandle(process);
        }
        thread
    };
    let path = String::from_utf16_lossy(&buffer[..length as usize]);
    let name = path.rsplit('\\').next().unwrap_or_default();
    (name.to_owned(), thread)
}

fn password(thread: u32, automation: Option<&IUIAutomation>) -> bool {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    let mut class = [0u16; 64];
    // SAFETY: the size is said, and a window that is gone gives nothing.
    let old_field = unsafe {
        GetGUIThreadInfo(thread, &mut info) != 0 && !info.hwndFocus.is_null() && {
            let length = GetClassNameW(info.hwndFocus, class.as_mut_ptr(), class.len() as i32);
            String::from_utf16_lossy(&class[..length.max(0) as usize])
                .to_lowercase()
                .contains("edit")
                && GetWindowLongW(info.hwndFocus, GWL_STYLE) & PASSWORD_STYLE != 0
        }
    };
    old_field
        // Without an answer it may be a password field, so it counts as one.
        || automation.is_none_or(|automation| {
            // SAFETY: the interface is alive, on the thread that made it.
            let focused = unsafe { automation.GetFocusedElement() };
            focused
                .and_then(|element| unsafe { element.CurrentIsPassword() })
                .map_or(true, |yes| yes.as_bool())
        })
}

fn clipboard() -> String {
    // SAFETY: the data is only read while the clipboard is open and the memory
    // locked, and never past its size.
    unsafe {
        if OpenClipboard(null_mut()) == 0 {
            return String::new();
        }
        let mut text = String::new();
        let data = GetClipboardData(UNICODE_TEXT);
        let start = if data.is_null() {
            null_mut()
        } else {
            GlobalLock(data)
        };
        if !start.is_null() {
            let most = (GlobalSize(data) / 2).min(fill::LONGEST * 2);
            let units = std::slice::from_raw_parts(start.cast::<u16>(), most);
            let end = units.iter().position(|unit| *unit == 0).unwrap_or(most);
            text = String::from_utf16_lossy(&units[..end]);
            GlobalUnlock(data);
        }
        CloseClipboard();
        text
    }
}

fn replace(found: usize, saved: &Saved, parent: HANDLE, automation: Option<&IUIAutomation>) {
    let Some(code) = saved.codes.get(found) else {
        return;
    };
    let count = heard(|heard| heard.count);
    // SAFETY: it takes nothing.
    let window = unsafe { GetForegroundWindow() };
    let (app, thread) = program(window);
    if rules::name(&app) == "shellwiz"
        || rules::is_off(&app, &saved.off)
        || password(thread, automation)
    {
        return;
    }
    let text = if fill::needs_clipboard(&code.text) {
        clipboard()
    } else {
        String::new()
    };
    let with = fill::With {
        now: local_now(),
        clipboard: &text,
    };
    let (text, after) = fill::fill(&code.text, &with);
    // Held Shift would make Left select, and Control would delete words.
    let until = Instant::now() + LET_GO;
    let modifiers = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN];
    while modifiers.into_iter().any(held) {
        if Instant::now() > until || pump(parent, 20) {
            return;
        }
    }
    pump(parent, 0);
    // SAFETY: it takes nothing.
    if heard(|heard| heard.count) != count || unsafe { GetForegroundWindow() } != window {
        return;
    }
    send(&inputs(code.code.chars().count(), &text, after));
}

/// Backspace for the code, the text, and Left to where the cursor belongs.
fn inputs(back: usize, text: &str, after: usize) -> Vec<(u16, u16, u32)> {
    let mut keys = vec![(VK_BACK, 0, 0); back];
    for letter in text.chars() {
        match letter {
            '\n' => keys.push((VK_RETURN, 0, 0)),
            '\t' => keys.push((VK_TAB, 0, 0)),
            letter => {
                let mut units = [0; 2];
                let units = letter.encode_utf16(&mut units);
                keys.extend(units.iter().map(|unit| (0, *unit, KEYEVENTF_UNICODE)));
            }
        }
    }
    keys.extend(std::iter::repeat_n(
        (VK_LEFT, 0, KEYEVENTF_EXTENDEDKEY),
        after,
    ));
    keys
}

fn send(keys: &[(u16, u16, u32)]) {
    let events: Vec<INPUT> = keys
        .iter()
        .flat_map(|&(key, unit, flags)| {
            [flags, flags | KEYEVENTF_KEYUP].map(|flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: key,
                        wScan: unit,
                        dwFlags: flags,
                        dwExtraInfo: OURS,
                        ..Default::default()
                    },
                },
            })
        })
        .collect();
    // SAFETY: the number and the size of the events are right.
    let sent = unsafe {
        SendInput(
            events.len() as u32,
            events.as_ptr(),
            size_of::<INPUT>() as i32,
        )
    };
    // Another program can keep all input out for a moment.
    if (sent as usize) < events.len() {
        crate::log("Windows did not take the whole text of a short code.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_taken_back_before_its_text() {
        let keys = inputs(2, "a\n😀", 1);
        let virtual_keys: Vec<u16> = keys.iter().map(|key| key.0).collect();
        assert_eq!(
            virtual_keys,
            [VK_BACK, VK_BACK, 0, VK_RETURN, 0, 0, VK_LEFT]
        );
        assert_eq!((keys[4].1, keys[5].1), (0xd83d, 0xde00));
    }

    #[test]
    fn the_clock_of_the_computer_becomes_seconds() {
        let now = SYSTEMTIME {
            wYear: 1970,
            wMonth: 1,
            wDay: 2,
            wHour: 1,
            wMinute: 1,
            wSecond: 1,
            ..Default::default()
        };
        assert_eq!(seconds(&now), 86_400 + 3661);
    }

    #[test]
    fn marks_that_cannot_be_composed_stop_the_matching() {
        assert!(dead('´') == Stroke::Dead('´'));
        assert!(dead('"') == Stroke::Compose);
    }
}
