//! Windows calls shared by the desktop and its installer.
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::UI::HiDpi::*;

pub fn hwnd(frame: &impl HasWindowHandle) -> isize {
    match frame.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
        _ => 0,
    }
}

pub fn init_dpi() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn local_time() -> crate::LocalTime {
    use windows_sys::Win32::{Foundation::SYSTEMTIME, System::SystemInformation::GetLocalTime};
    let mut time = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut time) };
    crate::LocalTime {
        year: i32::from(time.wYear),
        month: time.wMonth,
        day: time.wDay,
        weekday: time.wDayOfWeek,
        hour: time.wHour,
        minute: time.wMinute,
        second: time.wSecond,
    }
}

pub fn settings_base() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from)
}

/// The name of the signed-in account.
pub fn person() -> String {
    std::env::var("USERNAME").unwrap_or_default()
}
