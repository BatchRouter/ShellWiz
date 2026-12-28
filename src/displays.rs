//! Read-only display and Explorer tray placement for ShellWiz taskbars.

use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, RECT, S_OK};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MONITORINFOEXW, MonitorFromWindow,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForSystem, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, MONITORINFOF_PRIMARY,
};
use windows_sys::core::{BOOL, w};

#[derive(Clone)]
pub struct Display {
    pub device: String,
    pub bounds: RECT,
    pub primary: bool,
    pub tray: isize,
    pub dpi: u32,
}

struct Monitor {
    handle: HMONITOR,
    display: Display,
}

struct Tray {
    monitor: HMONITOR,
    hwnd: HWND,
    secondary: bool,
}

/// Collect the displays that should have a bar. Call after process DPI initialization.
pub fn snapshot(standalone: bool) -> Result<Vec<Display>, String> {
    let monitors = enumerate()?;
    let mut trays = Vec::new();
    if !standalone && unsafe { EnumWindows(Some(add_tray), &raw mut trays as LPARAM) } == 0 {
        return Err(format!(
            "Enumerating taskbars: {}",
            io::Error::last_os_error()
        ));
    }
    taskbar_displays(monitors, &trays, multi_monitor_preference(), standalone)
}

pub fn all() -> Result<Vec<Display>, String> {
    Ok(enumerate()?.into_iter().map(|m| m.display).collect())
}

fn enumerate() -> Result<Vec<Monitor>, String> {
    let mut monitors = Vec::new();
    if unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(add_monitor),
            &raw mut monitors as LPARAM,
        )
    } == 0
    {
        return Err(format!(
            "Enumerating displays: {}",
            io::Error::last_os_error()
        ));
    }

    Ok(monitors)
}

unsafe extern "system" fn add_monitor(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) } == 0 {
        // A monitor can disappear between enumeration and this query.
        return 1;
    }
    let bounds = info.monitorInfo.rcMonitor;
    let device =
        String::from_utf16_lossy(info.szDevice.split(|&unit| unit == 0).next().unwrap_or(&[]));
    if device.is_empty() || bounds.right <= bounds.left || bounds.bottom <= bounds.top {
        return 1;
    }

    // EnumDisplayMonitors calls this synchronously with the vector in snapshot.
    let monitors = unsafe { &mut *(data as *mut Vec<Monitor>) };
    monitors.push(Monitor {
        handle: monitor,
        display: Display {
            device,
            bounds,
            primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            tray: 0,
            dpi: monitor_dpi(monitor),
        },
    });
    1
}

pub(crate) fn monitor_dpi(monitor: HMONITOR) -> u32 {
    let (mut x, mut y) = (0, 0);
    if unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) } == S_OK && x != 0 {
        x
    } else {
        unsafe { GetDpiForSystem() }.max(96)
    }
}

unsafe extern "system" fn add_tray(hwnd: HWND, data: LPARAM) -> BOOL {
    let mut class = [0; 32];
    let length = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) } as usize;
    let name = &class[..length];
    let secondary = name
        .iter()
        .copied()
        .eq("Shell_SecondaryTrayWnd".encode_utf16());
    if secondary || name.iter().copied().eq("Shell_TrayWnd".encode_utf16()) {
        // The nearest display also covers an auto-hidden tray beyond the screen edge.
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        if !monitor.is_null() {
            // EnumWindows calls this synchronously with the vector in snapshot.
            let trays = unsafe { &mut *(data as *mut Vec<Tray>) };
            trays.push(Tray {
                monitor,
                hwnd,
                secondary,
            });
        }
    }
    1
}

fn multi_monitor_preference() -> Option<bool> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
            w!("MMTaskbarEnabled"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    (result == ERROR_SUCCESS && size == size_of::<u32>() as u32).then_some(value != 0)
}

fn taskbar_displays(
    monitors: Vec<Monitor>,
    trays: &[Tray],
    multi_monitor: Option<bool>,
    standalone: bool,
) -> Result<Vec<Display>, String> {
    let trays = if standalone { &[] } else { trays };
    let mut displays: Vec<_> = monitors
        .into_iter()
        .filter_map(
            |Monitor {
                 handle,
                 mut display,
             }| {
                let matching = || trays.iter().filter(|tray| tray.monitor == handle);
                let enabled = multi_monitor
                    .unwrap_or_else(|| standalone || matching().any(|tray| tray.secondary));
                if display.primary || enabled {
                    display.tray = matching()
                        .min_by_key(|tray| tray.secondary)
                        .map_or(0, |tray| tray.hwnd as isize);
                    Some(display)
                } else {
                    None
                }
            },
        )
        .collect();
    if !displays.iter().any(|display| display.primary) {
        return Err("Windows did not report a primary display.".into());
    }
    displays.sort_by(|a, b| {
        b.primary
            .cmp(&a.primary)
            .then_with(|| a.device.cmp(&b.device))
    });
    Ok(displays)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(id: i32, left: i32, top: i32, dpi: u32) -> Monitor {
        Monitor {
            handle: id as HMONITOR,
            display: Display {
                device: format!(r"\\.\DISPLAY{id}"),
                bounds: RECT {
                    left,
                    top,
                    right: left + 1920,
                    bottom: top + 1080,
                },
                primary: id == 1,
                tray: 0,
                dpi,
            },
        }
    }

    fn monitors() -> Vec<Monitor> {
        vec![
            monitor(2, -1920, -1080, 144),
            monitor(1, 0, 0, 96),
            monitor(3, 1920, 0, 192),
        ]
    }

    fn tray(id: isize, hwnd: isize, secondary: bool) -> Tray {
        Tray {
            monitor: id as HMONITOR,
            hwnd: hwnd as HWND,
            secondary,
        }
    }

    #[test]
    fn enabled_setting_includes_displays_without_explorer_trays() {
        let displays =
            taskbar_displays(monitors(), &[tray(2, 102, true)], Some(true), false).unwrap();
        assert_eq!(displays.len(), 3);
        assert!(displays[0].primary);
        assert_eq!(displays[0].tray, 0);
        assert_eq!(displays[1].device, r"\\.\DISPLAY2");
        assert_eq!(displays[1].tray, 102);
        assert_eq!(displays[1].bounds.left, -1920);
        assert_eq!(displays[1].bounds.top, -1080);
        assert_eq!(displays[1].dpi, 144);
        assert_eq!(displays[2].tray, 0);
        assert_eq!(displays[2].dpi, 192);
    }

    #[test]
    fn disabled_setting_takes_precedence_over_a_secondary_tray() {
        let trays = [tray(1, 101, false), tray(2, 102, true)];
        let displays = taskbar_displays(monitors(), &trays, Some(false), false).unwrap();
        assert_eq!(displays.len(), 1);
        assert!(displays[0].primary);
        assert_eq!(displays[0].tray, 101);
    }

    #[test]
    fn missing_setting_uses_secondary_tray_placement() {
        let trays = [tray(3, 103, true), tray(1, 109, true), tray(1, 101, false)];
        let displays = taskbar_displays(monitors(), &trays, None, false).unwrap();
        assert_eq!(displays.len(), 2);
        assert_eq!(displays[0].tray, 101);
        assert_eq!(displays[1].device, r"\\.\DISPLAY3");
        assert_eq!(displays[1].tray, 103);
    }

    #[test]
    fn shared_mode_without_trays_still_has_the_primary_display() {
        let displays = taskbar_displays(monitors(), &[], None, false).unwrap();
        assert_eq!(displays.len(), 1);
        assert!(displays[0].primary);
        assert_eq!(displays[0].tray, 0);
    }

    #[test]
    fn standalone_includes_each_display_without_trays() {
        for preference in [None, Some(true)] {
            let displays = taskbar_displays(monitors(), &[], preference, true).unwrap();
            assert_eq!(displays.len(), 3);
            assert!(displays[0].primary);
            assert!(displays.iter().all(|display| display.tray == 0));
            assert_eq!(displays[1].device, r"\\.\DISPLAY2");
            assert_eq!(displays[1].bounds.left, -1920);
            assert_eq!(displays[1].bounds.top, -1080);
            assert_eq!(displays[1].dpi, 144);
        }
    }

    #[test]
    fn standalone_honors_disabled_secondaries_and_never_uses_tray_handles() {
        let trays = [tray(1, 101, false), tray(2, 102, true)];
        let displays = taskbar_displays(monitors(), &trays, Some(false), true).unwrap();
        assert_eq!(displays.len(), 1);
        assert!(displays[0].primary);
        assert_eq!(displays[0].tray, 0);
    }
}
