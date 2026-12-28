use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, GetSysColorBrush};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW, GetMessageW,
    IDC_ARROW, IsWindowVisible, LoadCursorW, MSG, RegisterClassW, SW_SHOWNOACTIVATE, ShowWindow,
    TranslateMessage, WM_CLOSE, WM_NCCALCSIZE, WNDCLASSW, WNDPROC, WS_OVERLAPPEDWINDOW,
};
use windows_sys::core::{PCWSTR, w};

const STANDARD_CLASS: PCWSTR = w!("WizFrameProbeStandard");
const CUSTOM_CLASS: PCWSTR = w!("WizFrameProbeCustom");

pub(crate) fn run() -> Result<(), String> {
    crate::session::ensure_probe_desktop()?;
    crate::native::init_dpi();
    let pid = std::env::args()
        .nth(2)
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|&pid| pid != 0 && pid != std::process::id())
        .ok_or("The window frame probe needs a separate fixture process.")?;
    let standard = fixture_hwnd(STANDARD_CLASS, pid)
        .ok_or("The fixture process did not expose its classic frame window.")?;
    let custom = fixture_hwnd(CUSTOM_CLASS, pid)
        .ok_or("The fixture process did not expose its custom frame window.")?;
    super::exercise(standard, custom)
}

fn fixture_hwnd(class: PCWSTR, pid: u32) -> Option<isize> {
    let hwnd = unsafe { FindWindowW(class, null()) };
    (crate::native::alive(hwnd as isize, pid) && unsafe { IsWindowVisible(hwnd) } != 0)
        .then_some(hwnd as isize)
}

pub(crate) fn fixture() -> Result<(), String> {
    crate::session::ensure_probe_desktop()?;
    crate::native::init_dpi();
    let classic = FixtureWindow::new(
        STANDARD_CLASS,
        w!("Classic Win32 frame"),
        56,
        Some(DefWindowProcW),
    )?;
    let custom = FixtureWindow::new(
        CUSTOM_CLASS,
        w!("Custom client-side title bar"),
        140,
        Some(custom_frame_proc),
    )?;
    crate::session::chrome_fixture_ready()?;

    let mut message = MSG::default();
    loop {
        match unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } {
            -1 => {
                return Err(format!(
                    "Reading fixture messages: {}",
                    io::Error::last_os_error()
                ));
            }
            0 => return Ok(()),
            _ => {}
        }
        // The controller requests closure by posting to a window in this process.
        // Dropping both guards then closes both fixtures on their owning thread.
        if message.message == WM_CLOSE && (message.hwnd == classic.0 || message.hwnd == custom.0) {
            return Ok(());
        }
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

struct FixtureWindow(HWND);

impl FixtureWindow {
    fn new(class_name: PCWSTR, title: PCWSTR, offset: i32, proc: WNDPROC) -> Result<Self, String> {
        let instance = unsafe { GetModuleHandleW(null()) };
        let class = WNDCLASSW {
            lpfnWndProc: proc,
            hInstance: instance,
            hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
            hbrBackground: unsafe { GetSysColorBrush(COLOR_WINDOW) },
            lpszClassName: class_name,
            ..Default::default()
        };
        if unsafe { RegisterClassW(&class) } == 0 {
            return Err(format!(
                "Registering the frame fixture class: {}",
                io::Error::last_os_error()
            ));
        }
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                class_name,
                title,
                WS_OVERLAPPEDWINDOW,
                offset,
                offset,
                480,
                288,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(format!(
                "Creating the frame fixture window: {}",
                io::Error::last_os_error()
            ));
        }
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Ok(Self(hwnd))
    }
}

impl Drop for FixtureWindow {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

unsafe extern "system" fn custom_frame_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCALCSIZE {
        // Keep the classic window styles while extending the client over the caption.
        return 0;
    }
    unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
}
