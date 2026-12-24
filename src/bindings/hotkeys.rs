//! Global hotkeys owned by the taskbar window.
use shellwiz::keywiz::Shortcut;
use windows_sys::Win32::{Foundation::HWND, UI::Input::KeyboardAndMouse::*};

pub struct Hotkeys {
    hwnd: isize,
    registered: Vec<i32>,
}

impl Hotkeys {
    pub fn new(hwnd: isize) -> Self {
        Self {
            hwnd,
            registered: vec![],
        }
    }
    pub fn clear(&mut self) {
        for id in self.registered.drain(..) {
            unsafe {
                UnregisterHotKey(self.hwnd as HWND, id);
            }
        }
    }
    pub fn register(&mut self, id: i32, c: Shortcut) -> bool {
        if unsafe {
            RegisterHotKey(
                self.hwnd as HWND,
                id,
                c.windows_modifiers() | MOD_NOREPEAT,
                c.key as u32,
            )
        } == 0
        {
            return false;
        }
        self.registered.push(id);
        true
    }
    /// Windows keeps registrations across keyboard layout changes.
    pub fn outdated(&self) -> bool {
        false
    }
}
