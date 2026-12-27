use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use eframe::egui::Color32;
use windows_sys::Win32::Foundation::{
    DWM_E_COMPOSITIONDISABLED, E_INVALIDARG, E_NOTIMPL, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT,
    DWMWCP_DONOTROUND, DWMWCP_ROUND, DWMWCP_ROUNDSMALL, DwmGetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, CombineRgn, CreateRectRgn, CreateRoundRectRgn, DC_BRUSH, DeleteObject, EndPaint,
    FillRect, GetStockObject, HRGN, InvalidateRect, NULLREGION, PAINTSTRUCT, RGN_DIFF,
    SetDCBrushColor, SetWindowRgn,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GW_HWNDPREV, GWL_EXSTYLE, GWLP_USERDATA,
    GetPropW, GetWindow, GetWindowLongPtrW, GetWindowLongW, GetWindowThreadProcessId,
    HTTRANSPARENT, HWND_TOP, IsIconic, IsWindowArranged, IsWindowVisible, LWA_ALPHA, MA_NOACTIVATE,
    RegisterClassW, RemovePropW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetPropW, SetWindowLongPtrW,
    SetWindowPos, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows_sys::core::{PCWSTR, w};

use super::detect::Candidate;

const CLASS: PCWSTR = w!("ShellWizChromeOutline");
const TARGET_PROPERTY: PCWSTR = w!("ShellWizChromeTarget");

pub(super) struct Outline {
    hwnd: HWND,
    target: isize,
    pid: u32,
    bounds: Option<[i32; 4]>,
    shape: Option<(i32, i32, i32)>,
    color: Option<Color32>,
}

impl Outline {
    pub(super) fn new(candidate: &Candidate) -> Option<Self> {
        static REGISTERED: OnceLock<bool> = OnceLock::new();
        let instance = unsafe { GetModuleHandleW(null()) };
        if !*REGISTERED.get_or_init(|| unsafe {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: CLASS,
                ..Default::default()
            }) != 0
        }) {
            return None;
        }

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                CLASS,
                null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if hwnd.is_null() {
            return None;
        }

        let outline = Self {
            hwnd,
            target: candidate.hwnd,
            pid: candidate.pid,
            bounds: None,
            shape: None,
            color: None,
        };
        (unsafe { SetPropW(hwnd, TARGET_PROPERTY, candidate.hwnd as HWND) } != 0).then_some(outline)
    }

    pub(super) fn hwnd(&self) -> isize {
        self.hwnd as isize
    }

    pub(super) fn update(&mut self, candidate: &Candidate, color: Color32) -> bool {
        let target = candidate.hwnd as HWND;
        if candidate.hwnd != self.target
            || candidate.pid != self.pid
            || !target_is_visible(target, self.pid)
        {
            return false;
        }
        let Some(radius) = corner_radius(candidate) else {
            return false;
        };
        let RECT {
            left,
            top,
            right,
            bottom,
        } = candidate.frame;
        let (width, height) = (right - left, bottom - top);
        if width <= 2 || height <= 2 {
            return false;
        }
        let bounds = [left, top, width, height];
        let shape = (width, height, radius.min(width / 2).min(height / 2));
        let shape_changed = self.shape != Some(shape);
        let bounds_changed = self.bounds != Some(bounds);
        let color_changed = self.color != Some(color);

        if shape_changed && !install_ring(self.hwnd, shape) {
            return false;
        }
        if color_changed {
            let [red, green, blue, alpha] = color.to_srgba_unmultiplied();
            let rgb = u32::from(red) | u32::from(green) << 8 | u32::from(blue) << 16;
            unsafe {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, rgb as isize);
                if SetLayeredWindowAttributes(self.hwnd, 0, alpha, LWA_ALPHA) == 0 {
                    return false;
                }
            }
        }

        let insert_after = insert_after(self.hwnd, target);
        if bounds_changed || insert_after.is_some() {
            let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW;
            if !bounds_changed {
                flags |= SWP_NOMOVE | SWP_NOSIZE;
            }
            if insert_after.is_none() {
                flags |= SWP_NOZORDER;
            }
            if unsafe {
                SetWindowPos(
                    self.hwnd,
                    insert_after.unwrap_or(HWND_TOP),
                    left,
                    top,
                    width,
                    height,
                    flags,
                )
            } == 0
            {
                return false;
            }
        }
        // A concurrent z-order change can promote the insertion point. Drop the
        // overlay if Windows consequently moved it into the topmost band.
        if is_topmost(self.hwnd) {
            return false;
        }
        if shape_changed || color_changed {
            unsafe { InvalidateRect(self.hwnd, null(), 0) };
        }
        self.bounds = Some(bounds);
        self.shape = Some(shape);
        self.color = Some(color);
        true
    }
}

impl Drop for Outline {
    fn drop(&mut self) {
        unsafe {
            RemovePropW(self.hwnd, TARGET_PROPERTY);
            DestroyWindow(self.hwnd);
        }
    }
}

fn target_is_visible(hwnd: HWND, pid: u32) -> bool {
    let mut actual_pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut actual_pid) != 0
            && actual_pid == pid
            && IsWindowVisible(hwnd) != 0
            && IsIconic(hwnd) == 0
            && !is_topmost(hwnd)
    }
}

fn is_topmost(hwnd: HWND) -> bool {
    (unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST) != 0
}

/// Keep same-target caption and outline windows together without reordering
/// either on every update. HWND_TOP means the top of the non-topmost band here.
pub(super) fn insert_after(overlay: HWND, target: HWND) -> Option<HWND> {
    let mut previous = unsafe { GetWindow(target, GW_HWNDPREV) };
    if previous != overlay && !previous.is_null() {
        let mut pid = 0;
        if unsafe { GetPropW(previous, TARGET_PROPERTY) } == target {
            unsafe { GetWindowThreadProcessId(previous, &mut pid) };
            if pid == std::process::id() {
                previous = unsafe { GetWindow(previous, GW_HWNDPREV) };
            }
        }
    }
    if previous == overlay {
        None
    } else if previous.is_null() || is_topmost(previous) {
        Some(HWND_TOP)
    } else {
        Some(previous)
    }
}

pub(super) fn corner_radius(candidate: &Candidate) -> Option<i32> {
    let hwnd = candidate.hwnd as HWND;
    if candidate.maximized || unsafe { IsWindowArranged(hwnd) } != 0 {
        return Some(0);
    }
    let mut preference: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_DEFAULT;
    let status = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&mut preference as *mut DWM_WINDOW_CORNER_PREFERENCE).cast(),
            size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        )
    };
    radius_for_preference(status, preference, candidate.dpi)
}

fn radius_for_preference(
    status: i32,
    preference: DWM_WINDOW_CORNER_PREFERENCE,
    dpi: u32,
) -> Option<i32> {
    // DWMWA_WINDOW_CORNER_PREFERENCE was added in Windows 11. Earlier
    // desktops (including Server 2022) use square native window frames.
    // These errors mean DWM has no corner policy. Other failures, such as a
    // stale handle, must still make the overlay disappear.
    if matches!(status, E_INVALIDARG | E_NOTIMPL | DWM_E_COMPOSITIONDISABLED) {
        return Some(0);
    }
    if status < 0 {
        return None;
    }
    let radius = match preference {
        DWMWCP_DONOTROUND => 0,
        DWMWCP_ROUNDSMALL => 4,
        DWMWCP_DEFAULT | DWMWCP_ROUND => 8,
        _ => return None,
    };
    Some(((radius * dpi + 48) / 96) as i32)
}

fn install_ring(hwnd: HWND, (width, height, radius): (i32, i32, i32)) -> bool {
    let outer = rounded_region(0, width, height, radius);
    let inner = rounded_region(1, width - 1, height - 1, (radius - 1).max(0));
    let installed = !outer.is_null()
        && !inner.is_null()
        && unsafe { CombineRgn(outer, outer, inner, RGN_DIFF) } > NULLREGION
        && unsafe { SetWindowRgn(hwnd, outer, 1) } != 0;
    unsafe {
        if !inner.is_null() {
            DeleteObject(inner);
        }
        // On success SetWindowRgn takes ownership of the outer region.
        if !outer.is_null() && !installed {
            DeleteObject(outer);
        }
    }
    installed
}

fn rounded_region(inset: i32, right: i32, bottom: i32, radius: i32) -> HRGN {
    unsafe {
        if radius == 0 {
            CreateRectRgn(inset, inset, right, bottom)
        } else {
            // CreateRoundRectRgn's effective right and bottom bounds are one
            // pixel smaller than CreateRectRgn's with the same arguments.
            CreateRoundRectRgn(inset, inset, right + 1, bottom + 1, radius * 2, radius * 2)
        }
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            unsafe {
                let dc = BeginPaint(hwnd, &mut paint);
                if !dc.is_null() {
                    SetDCBrushColor(dc, GetWindowLongPtrW(hwnd, GWLP_USERDATA) as u32);
                    FillRect(dc, &paint.rcPaint, GetStockObject(DC_BRUSH));
                }
                EndPaint(hwnd, &paint);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::{E_HANDLE, S_OK};

    #[test]
    fn unavailable_dwm_corner_preferences_use_square_native_frames() {
        for error in [E_INVALIDARG, E_NOTIMPL, DWM_E_COMPOSITIONDISABLED] {
            assert_eq!(radius_for_preference(error, DWMWCP_DEFAULT, 96), Some(0));
        }
        assert_eq!(radius_for_preference(E_HANDLE, DWMWCP_DEFAULT, 96), None);
        assert_eq!(radius_for_preference(S_OK, DWMWCP_DEFAULT, 144), Some(12));
        assert_eq!(radius_for_preference(S_OK, DWMWCP_ROUNDSMALL, 144), Some(6));
        assert_eq!(radius_for_preference(S_OK, DWMWCP_DONOTROUND, 144), Some(0));
        assert_eq!(radius_for_preference(S_OK, 99, 144), None);
    }
}
