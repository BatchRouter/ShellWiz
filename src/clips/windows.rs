//! A window that nobody sees hears about copies, reads them and offers a
//! chosen one.

use super::{
    Copied,
    list::{Content, PICTURE_MOST, TEXT_MOST},
    skip,
};
use std::{
    ptr::{null, null_mut},
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::{GlobalFree, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            DataExchange::{
                AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
                GetClipboardOwner, IsClipboardFormatAvailable, OpenClipboard,
                RegisterClipboardFormatW, SetClipboardData,
            },
            LibraryLoader::GetModuleHandleW,
            Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock},
            Ole::{CF_HDROP, CF_UNICODETEXT},
            StationsAndDesktops::{CloseDesktop, DESKTOP_SWITCHDESKTOP, OpenInputDesktop},
        },
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, HWND_MESSAGE, MSG,
            PostMessageW, PostQuitMessage, RegisterClassW, WM_CLIPBOARDUPDATE, WM_CLOSE,
            WM_DESTROY, WNDCLASSW,
        },
    },
    core::w,
};

/// Listens until the last of these is gone.
#[derive(Clone)]
pub struct Listener(Arc<Hidden>);

/// The handle of the window, as a number so that threads can share it.
struct Hidden(usize);

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: posting to a window that is gone only fails.
        unsafe { PostMessageW(self.0 as HWND, WM_CLOSE, 0, 0) };
    }
}

impl Listener {
    pub fn start() -> Result<Self, String> {
        let (made, hears) = mpsc::channel();
        thread::Builder::new()
            .name("shellwiz-clips".into())
            .spawn(move || listen(&made))
            .map_err(|error| error.to_string())?;
        match hears.recv() {
            Ok(window) if window != 0 => Ok(Self(Arc::new(Hidden(window)))),
            _ => Err("The clipboard cannot be read here.".into()),
        }
    }

    pub fn offer(&self, content: &Content) -> Result<(), String> {
        let (format, bytes) = match content {
            Content::Text(text) => {
                let wide = text.encode_utf16().chain([0]);
                let bytes = wide.flat_map(u16::to_le_bytes).collect();
                (u32::from(CF_UNICODETEXT), bytes)
            }
            Content::Picture(picture) => (registered(w!("PNG")), picture.png.clone()),
        };
        let failed = || "The clipboard is in use.".to_owned();
        let _open = Open::new(self.0.0 as HWND).ok_or_else(failed)?;
        put(format, &bytes).then_some(()).ok_or_else(failed)
    }
}

fn listen(made: &mpsc::Sender<usize>) {
    let class = w!("WizClipboardListener");
    // SAFETY: the class and the window live as long as this thread's loop.
    let window = unsafe {
        let instance = GetModuleHandleW(null());
        let mut kind: WNDCLASSW = std::mem::zeroed();
        kind.lpfnWndProc = Some(answer);
        kind.hInstance = instance;
        kind.lpszClassName = class;
        // It fails the second time, and the class is still there then.
        RegisterClassW(&kind);
        let window = CreateWindowExW(
            0,
            class,
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            instance,
            null(),
        );
        if !window.is_null() && AddClipboardFormatListener(window) == 0 {
            PostMessageW(window, WM_CLOSE, 0, 0);
            let _ = made.send(0);
        } else {
            let _ = made.send(window as usize);
        }
        window
    };
    if window.is_null() {
        return;
    }
    // SAFETY: a zeroed message is valid to write into.
    unsafe {
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn answer(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_CLIPBOARDUPDATE => {
            if let Some(copied) = read(window) {
                super::copied(copied);
            }
            0
        }
        // SAFETY: called on the thread of the window.
        WM_DESTROY => unsafe {
            PostQuitMessage(0);
            0
        },
        // SAFETY: the arguments are the ones that were given.
        _ => unsafe { DefWindowProcW(window, message, w, l) },
    }
}

/// The clipboard, open until this is gone.
struct Open;

impl Open {
    fn new(window: HWND) -> Option<Self> {
        // Another program can hold it for a moment.
        for _ in 0..10 {
            // SAFETY: the handle is only passed on.
            if unsafe { OpenClipboard(window) } != 0 {
                return Some(Self);
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: it was opened by this thread.
        unsafe { CloseClipboard() };
    }
}

fn registered(name: *const u16) -> u32 {
    // SAFETY: the name is a constant that ends with zero.
    unsafe { RegisterClipboardFormatW(name) }
}

fn offered(format: u32) -> bool {
    // SAFETY: asks only about a number.
    unsafe { IsClipboardFormatAvailable(format) != 0 }
}

/// The secure desktop has the input while the screen is locked.
fn locked() -> bool {
    // SAFETY: the handle is closed at once.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
        if desktop.is_null() {
            return true;
        }
        CloseDesktop(desktop);
    }
    false
}

fn read(window: HWND) -> Option<Copied> {
    // SAFETY: asks only who owns it.
    if locked() || unsafe { GetClipboardOwner() } == window {
        return None;
    }
    let _open = Open::new(window)?;
    let history = registered(w!("CanIncludeInClipboardHistory"));
    let allowed = offered(history).then(|| {
        let value = get(history, 64)?;
        value.first_chunk().copied().map(u32::from_le_bytes)
    });
    let excluded = offered(registered(w!(
        "ExcludeClipboardContentFromMonitorProcessing"
    )));
    if skip::by_marks(excluded, allowed, offered(u32::from(CF_HDROP))) {
        return None;
    }
    let text = u32::from(CF_UNICODETEXT);
    if offered(text) {
        let bytes = get(text, TEXT_MOST * 2 + 2)?;
        let wide: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .take_while(|unit| *unit != 0)
            .collect();
        return Some(Copied::Text(String::from_utf16_lossy(&wide)));
    }
    get(registered(w!("PNG")), PICTURE_MOST).map(Copied::Png)
}

/// The bytes of one format of the open clipboard.
fn get(format: u32, most: usize) -> Option<Vec<u8>> {
    // SAFETY: the memory belongs to the clipboard, which stays open, and only
    // as much is read as it says it has.
    unsafe {
        let handle = GetClipboardData(format);
        if handle.is_null() {
            return None;
        }
        let size = GlobalSize(handle);
        if size == 0 || size > most {
            return None;
        }
        let memory = GlobalLock(handle);
        if memory.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(memory.cast::<u8>(), size).to_vec();
        GlobalUnlock(handle);
        Some(bytes)
    }
}

/// Replaces what is on the open clipboard.
fn put(format: u32, bytes: &[u8]) -> bool {
    // SAFETY: the new memory is as large as what is copied into it. The
    // clipboard owns it after `SetClipboardData` succeeds.
    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if handle.is_null() {
            return false;
        }
        let memory = GlobalLock(handle);
        if memory.is_null() {
            GlobalFree(handle);
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), memory.cast::<u8>(), bytes.len());
        GlobalUnlock(handle);
        if EmptyClipboard() == 0 || SetClipboardData(format, handle).is_null() {
            GlobalFree(handle);
            return false;
        }
        true
    }
}
