use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use eframe::egui::Color32;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_VISIBLE_FRAME_BORDER_THICKNESS, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    DwmGetWindowAttribute, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
    BLENDFUNCTION, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    CreatePen, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_END_ELLIPSIS, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FW_SEMIBOLD, GdiFlush, HBITMAP,
    HDC, HGDIOBJ, OUT_DEFAULT_PRECIS, PS_SOLID, Polyline, SelectObject, SetBkMode, SetTextColor,
    TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CopyIcon, CreateWindowExW, DI_NORMAL, DefWindowProcW, DestroyIcon, DestroyWindow, DrawIconEx,
    GCLP_HICON, GCLP_HICONSM, GWL_EXSTYLE, GetPhysicalCursorPos, GetSystemMetrics, GetWindowLongW,
    GetWindowThreadProcessId, HICON, HTTRANSPARENT, HWND_TOP, ICON_BIG, ICON_SMALL, ICON_SMALL2,
    IDI_APPLICATION, IsIconic, IsWindowVisible, LoadIconW, MA_NOACTIVATE, RegisterClassW,
    RemovePropW, SM_SWAPBUTTON, SMTO_ABORTIFHUNG, SMTO_BLOCK, SMTO_ERRORONEXIT, SW_HIDE,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SendMessageTimeoutW, SetPropW, SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow,
    WM_GETICON, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WindowFromPhysicalPoint,
};
use windows_sys::core::{PCWSTR, w};
use wiz_ui::Palette;

use super::detect::Candidate;
use super::outline::{corner_radius, insert_after};

const CLASS: PCWSTR = w!("ShellWizChromeCaption");
const TARGET_PROPERTY: PCWSTR = w!("ShellWizChromeTarget");
const POSITION_FLAGS: u32 = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOSIZE;
const CLOSE_HOVER: Color32 = Color32::from_rgb(196, 43, 28);
const CLOSE_PRESSED: Color32 = Color32::from_rgb(164, 38, 26);

#[derive(Clone, Copy, PartialEq, Eq)]
struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl From<RECT> for Bounds {
    fn from(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

impl Bounds {
    fn width(self) -> i32 {
        self.right - self.left
    }

    fn height(self) -> i32 {
        self.bottom - self.top
    }

    fn intersection(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    fn relative_to(self, origin: Self) -> Self {
        Self {
            left: self.left - origin.left,
            top: self.top - origin.top,
            right: self.right - origin.left,
            bottom: self.bottom - origin.top,
        }
    }

    fn inset(self, pixels: i32) -> Self {
        Self {
            left: self.left + pixels,
            top: self.top + pixels,
            right: self.right - pixels,
            bottom: self.bottom - pixels,
        }
    }

    fn contains(self, point: POINT) -> bool {
        (self.left..self.right).contains(&point.x) && (self.top..self.bottom).contains(&point.y)
    }
}

fn scaled(points: i32, dpi: u32) -> i32 {
    (points * dpi as i32 + 48) / 96
}

#[derive(Clone, PartialEq, Eq)]
struct Layout {
    width: i32,
    height: i32,
    buttons: [Bounds; 3],
    icon: Option<Bounds>,
    corners: Bounds,
    radius: i32,
    dpi: u32,
    maximized: bool,
}

impl Layout {
    fn new(candidate: &Candidate) -> Option<(Bounds, Self)> {
        let frame = Bounds::from(candidate.frame);
        let (rim, radius) = frame_inset(candidate);
        let inside = frame.inset(rim);
        let bounds = Bounds::from(candidate.caption).intersection(inside);
        let (width, height) = (bounds.width(), bounds.height());
        // Bound bitmap size independently of external window dimensions.
        if !(1..=16_384).contains(&width) || !(1..=512).contains(&height) {
            return None;
        }
        let local = |rect: RECT| Bounds::from(rect).intersection(bounds).relative_to(bounds);
        let buttons = [candidate.minimize, candidate.maximize, candidate.close].map(local);
        let glyph_span = scaled(12, candidate.dpi);
        if buttons
            .iter()
            .any(|rect| rect.width() < glyph_span || rect.height() < glyph_span)
        {
            return None;
        }
        let icon = candidate
            .icon
            .map(local)
            .filter(|rect| rect.width() > 0 && rect.height() > 0);
        Some((
            bounds,
            Self {
                width,
                height,
                buttons,
                icon,
                corners: inside.relative_to(bounds),
                radius,
                dpi: candidate.dpi,
                maximized: candidate.maximized,
            },
        ))
    }
}

fn frame_inset(candidate: &Candidate) -> (i32, i32) {
    if candidate.maximized {
        return (0, 0);
    }
    let hwnd = candidate.hwnd as HWND;
    let mut rim = 1u32;
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_VISIBLE_FRAME_BORDER_THICKNESS as u32,
            (&mut rim as *mut u32).cast(),
            size_of::<u32>() as u32,
        );
    }
    let rim = rim.clamp(1, 8) as i32;
    let radius = (corner_radius(candidate).unwrap_or(0) - rim).max(0);
    (rim, radius)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Appearance {
    palette: Palette,
    focused: bool,
    hovered: Option<usize>,
    pressed: bool,
}

impl Appearance {
    fn new(candidate: &Candidate, palette: Palette, focused: bool) -> Self {
        let mut cursor = POINT::default();
        let hovered = if unsafe { GetPhysicalCursorPos(&mut cursor) } != 0 {
            [candidate.minimize, candidate.maximize, candidate.close]
                .into_iter()
                .position(|rect| Bounds::from(rect).contains(cursor))
                .filter(|_| unsafe { WindowFromPhysicalPoint(cursor) } == candidate.hwnd as HWND)
        } else {
            None
        };
        let pressed = hovered.is_some()
            && unsafe {
                let button = if GetSystemMetrics(SM_SWAPBUTTON) != 0 {
                    VK_RBUTTON
                } else {
                    VK_LBUTTON
                };
                GetAsyncKeyState(i32::from(button)) < 0
            };
        Self {
            palette,
            focused,
            hovered,
            pressed,
        }
    }
}

struct DrawnCaption {
    bounds: Bounds,
    layout: Layout,
    appearance: Appearance,
    title: String,
}

pub(super) struct Skin {
    window: HWND,
    target: HWND,
    pid: u32,
    icon: HICON,
    drawn: Option<DrawnCaption>,
}

impl Skin {
    pub(super) fn new(candidate: &Candidate) -> Option<Self> {
        static REGISTERED: OnceLock<bool> = OnceLock::new();
        let instance = unsafe { GetModuleHandleW(null()) };
        if instance.is_null()
            || !*REGISTERED.get_or_init(|| unsafe {
                RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(window_proc),
                    hInstance: instance,
                    lpszClassName: CLASS,
                    ..Default::default()
                }) != 0
            })
        {
            return None;
        }
        let window = unsafe {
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
        if window.is_null() {
            return None;
        }
        let skin = Self {
            window,
            target: candidate.hwnd as HWND,
            pid: candidate.pid,
            icon: null_mut(),
            drawn: None,
        };
        let no_rounding = DWMWCP_DONOTROUND;
        unsafe {
            DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&no_rounding as *const i32).cast(),
                size_of::<i32>() as u32,
            );
            if SetPropW(window, TARGET_PROPERTY, skin.target) == 0 {
                return None;
            }
        }
        let mut skin = skin;
        if candidate.icon.is_some() {
            skin.icon = copy_window_icon(skin.target, candidate.dpi);
        }
        Some(skin)
    }

    pub(super) fn hwnd(&self) -> isize {
        self.window as isize
    }

    pub(super) fn update(
        &mut self,
        candidate: &Candidate,
        palette: &Palette,
        focused: bool,
    ) -> bool {
        if self.target != candidate.hwnd as HWND
            || self.pid != candidate.pid
            || !valid_target(self.target, self.pid)
        {
            return false;
        }
        let Some((bounds, layout)) = Layout::new(candidate) else {
            return false;
        };
        let appearance = Appearance::new(candidate, *palette, focused);
        let already_drawn = self.drawn.as_ref().filter(|drawn| {
            drawn.layout == layout
                && drawn.appearance == appearance
                && drawn.title == candidate.title
        });
        let move_only = already_drawn.is_some_and(|drawn| drawn.bounds != bounds);
        let repaint = already_drawn.is_none();
        let mut visible = unsafe { IsWindowVisible(self.window) } != 0;
        if visible && insert_after(self.window, self.target).is_some() {
            // A foreground change can send independent overlays up or down the stack.
            unsafe { ShowWindow(self.window, SW_HIDE) };
            visible = false;
        }
        if repaint && !self.paint(bounds, &layout, appearance, &candidate.title) {
            return false;
        }
        let insertion = insert_after(self.window, self.target);
        if !visible || insertion.is_some() || move_only {
            let mut flags = POSITION_FLAGS;
            if !move_only {
                flags |= SWP_NOMOVE;
            }
            if insertion.is_none() {
                flags |= SWP_NOZORDER;
            }
            if !visible {
                flags |= SWP_SHOWWINDOW;
            }
            if unsafe {
                SetWindowPos(
                    self.window,
                    insertion.unwrap_or(HWND_TOP),
                    bounds.left,
                    bounds.top,
                    0,
                    0,
                    flags,
                )
            } == 0
                || insert_after(self.window, self.target).is_some()
            {
                return false;
            }
        }
        if topmost(self.window) {
            return false;
        }
        if repaint || move_only {
            self.drawn = Some(DrawnCaption {
                bounds,
                layout,
                appearance,
                title: candidate.title.clone(),
            });
        }
        true
    }

    fn paint(&self, bounds: Bounds, layout: &Layout, appearance: Appearance, title: &str) -> bool {
        let Some(mut surface) = Surface::new(layout.width, layout.height) else {
            return false;
        };
        let palette = appearance.palette;
        let title_ink = if appearance.focused {
            palette.text
        } else {
            palette.muted
        };
        surface.pixels().fill(pixel(palette.bg));
        if let Some(index) = appearance.hovered {
            let fill = match (index, appearance.pressed) {
                (2, true) => CLOSE_PRESSED,
                (2, false) => CLOSE_HOVER,
                (_, true) => palette.active,
                (_, false) => palette.hover,
            };
            surface.fill(layout.buttons[index], layout.width as usize, fill);
        }
        // The shared Wiz title row uses a single physical pixel for its bottom rule.
        surface.pixels()[(layout.height as usize - 1) * layout.width as usize..]
            .fill(pixel(palette.line));
        if let Some(icon_bounds) = layout.icon {
            let size = scaled(16, layout.dpi)
                .min(icon_bounds.width())
                .min(icon_bounds.height());
            unsafe {
                DrawIconEx(
                    surface.dc,
                    icon_bounds.left + (icon_bounds.width() - size) / 2,
                    icon_bounds.top + (icon_bounds.height() - size) / 2,
                    self.icon,
                    size,
                    size,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            }
        }
        if !surface.draw_title(layout, title, title_ink) {
            return false;
        }
        for (index, rect) in layout.buttons.iter().copied().enumerate() {
            let ink = match appearance.hovered {
                Some(2) if index == 2 => Color32::WHITE,
                Some(hovered) if hovered == index => palette.text,
                _ => palette.muted,
            };
            if !surface.draw_glyph(layout, rect, index, ink) {
                return false;
            }
        }
        // GDI may overwrite the fourth byte of a 32-bit DIB when painting text or icons.
        unsafe { GdiFlush() };
        for argb in surface.pixels() {
            *argb |= 0xff00_0000;
        }
        mask_corners(surface.pixels(), layout);

        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                self.window,
                null_mut(),
                &POINT {
                    x: bounds.left,
                    y: bounds.top,
                },
                &SIZE {
                    cx: layout.width,
                    cy: layout.height,
                },
                surface.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            ) != 0
        }
    }
}

impl Drop for Skin {
    fn drop(&mut self) {
        unsafe {
            RemovePropW(self.window, TARGET_PROPERTY);
            DestroyWindow(self.window);
            if !self.icon.is_null() {
                DestroyIcon(self.icon);
            }
        }
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

fn topmost(window: HWND) -> bool {
    (unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST) != 0
}

fn valid_target(window: HWND, expected_pid: u32) -> bool {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(window, &mut pid) };
    thread != 0
        && pid == expected_pid
        && unsafe { IsWindowVisible(window) != 0 && IsIconic(window) == 0 }
        && !topmost(window)
}

fn copy_window_icon(window: HWND, dpi: u32) -> HICON {
    unsafe {
        for kind in [ICON_SMALL2, ICON_SMALL, ICON_BIG] {
            let mut icon = 0;
            if SendMessageTimeoutW(
                window,
                WM_GETICON,
                kind as WPARAM,
                dpi as LPARAM,
                SMTO_ABORTIFHUNG | SMTO_BLOCK | SMTO_ERRORONEXIT,
                8,
                &mut icon,
            ) == 0
            {
                break;
            }
            if icon != 0 {
                let copy = CopyIcon(icon as HICON);
                if !copy.is_null() {
                    return copy;
                }
            }
        }
        for index in [GCLP_HICONSM, GCLP_HICON] {
            #[cfg(target_pointer_width = "64")]
            let icon = windows_sys::Win32::UI::WindowsAndMessaging::GetClassLongPtrW(window, index);
            #[cfg(target_pointer_width = "32")]
            let icon = windows_sys::Win32::UI::WindowsAndMessaging::GetClassLongW(window, index);
            if icon != 0 {
                let copy = CopyIcon(icon as HICON);
                if !copy.is_null() {
                    return copy;
                }
            }
        }
        CopyIcon(LoadIconW(null_mut(), IDI_APPLICATION))
    }
}

fn pixel(color: Color32) -> u32 {
    0xff00_0000 | (u32::from(color.r()) << 16) | (u32::from(color.g()) << 8) | u32::from(color.b())
}

fn gdi_color(color: Color32) -> u32 {
    u32::from(color.r()) | (u32::from(color.g()) << 8) | (u32::from(color.b()) << 16)
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    data: *mut u32,
    len: usize,
}

impl Surface {
    fn new(width: i32, height: i32) -> Option<Self> {
        let mut surface = Self {
            dc: unsafe { CreateCompatibleDC(null_mut()) },
            bitmap: null_mut(),
            previous: null_mut(),
            data: null_mut(),
            len: width as usize * height as usize,
        };
        if surface.dc.is_null() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        surface.bitmap = unsafe {
            CreateDIBSection(surface.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0)
        };
        if surface.bitmap.is_null() || bits.is_null() {
            return None;
        }
        surface.previous = unsafe { SelectObject(surface.dc, surface.bitmap) };
        if !selected(surface.previous) {
            return None;
        }
        surface.data = bits.cast();
        Some(surface)
    }

    fn pixels(&mut self) -> &mut [u32] {
        unsafe { std::slice::from_raw_parts_mut(self.data, self.len) }
    }

    fn fill(&mut self, bounds: Bounds, stride: usize, color: Color32) {
        let pixels = self.pixels();
        for y in bounds.top as usize..bounds.bottom as usize {
            let start = y * stride + bounds.left as usize;
            pixels[start..start + bounds.width() as usize].fill(pixel(color));
        }
    }

    fn draw_title(&self, layout: &Layout, title: &str, ink: Color32) -> bool {
        let padding = scaled(8, layout.dpi);
        let left = layout.icon.map_or(padding, |icon| icon.right + padding);
        let mut text_rect = RECT {
            left,
            top: 0,
            right: layout.buttons[0].left - padding,
            bottom: layout.height - 1,
        };
        if title.is_empty() || text_rect.right <= text_rect.left {
            return true;
        }
        let wide: Vec<_> = title.encode_utf16().collect();
        let font_height = scaled(14, layout.dpi).min(layout.height - 2);
        let font = unsafe {
            CreateFontW(
                -font_height,
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                ANTIALIASED_QUALITY as u32,
                DEFAULT_PITCH as u32,
                w!("Segoe UI"),
            )
        };
        self.with_object(font, || unsafe {
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, gdi_color(ink));
            DrawTextW(
                self.dc,
                wide.as_ptr(),
                wide.len() as i32,
                &mut text_rect,
                DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        })
    }

    fn draw_glyph(&self, layout: &Layout, rect: Bounds, index: usize, ink: Color32) -> bool {
        let center_x = (rect.left + rect.right - 1) / 2;
        let center_y = (rect.top + rect.bottom - 1) / 2;
        let radius = scaled(5, layout.dpi);
        let overlap = scaled(3, layout.dpi);
        let pen = unsafe { CreatePen(PS_SOLID, scaled(1, layout.dpi).max(1), gdi_color(ink)) };
        self.with_object(pen, || {
            let line = |points: &[(i32, i32)]| {
                let mut native = [POINT::default(); 5];
                for (point, &(x, y)) in native.iter_mut().zip(points) {
                    *point = POINT {
                        x: center_x + x,
                        y: center_y + y,
                    };
                }
                unsafe { Polyline(self.dc, native.as_ptr(), points.len() as i32) };
            };
            let square = |left, top, right, bottom| {
                line(&[
                    (left, top),
                    (right, top),
                    (right, bottom),
                    (left, bottom),
                    (left, top),
                ]);
            };
            match index {
                0 => line(&[(-radius, 0), (radius + 1, 0)]),
                1 if layout.maximized => {
                    let inner = radius - overlap;
                    square(-radius, -inner, inner, radius);
                    line(&[
                        (-inner, -inner),
                        (-inner, -radius),
                        (radius, -radius),
                        (radius, inner),
                        (inner, inner),
                    ]);
                }
                1 => square(-radius, -radius, radius, radius),
                _ => {
                    line(&[(-radius, -radius), (radius + 1, radius + 1)]);
                    line(&[(-radius, radius), (radius + 1, -radius - 1)]);
                }
            }
        })
    }

    fn with_object(&self, object: HGDIOBJ, draw: impl FnOnce()) -> bool {
        if object.is_null() {
            return false;
        }
        let previous = unsafe { SelectObject(self.dc, object) };
        let ok = selected(previous);
        if ok {
            draw();
            unsafe { SelectObject(self.dc, previous) };
        }
        unsafe { DeleteObject(object) };
        ok
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if selected(self.previous) {
                SelectObject(self.dc, self.previous);
            }
            if !self.dc.is_null() {
                DeleteDC(self.dc);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}

fn selected(object: HGDIOBJ) -> bool {
    !object.is_null() && object as isize != -1
}

fn mask_corners(pixels: &mut [u32], layout: &Layout) {
    let radius = layout.radius.min(layout.corners.width() / 2);
    if radius <= 0 {
        return;
    }
    let center_y = layout.corners.top + radius;
    let left = layout.corners.left + radius;
    let right = layout.corners.right - radius;
    for y in 0..center_y.clamp(0, layout.height) {
        let left_range = 0..left.clamp(0, layout.width);
        let right_range = right.clamp(0, layout.width)..layout.width;
        for (xs, cx) in [(left_range, left), (right_range, right)] {
            for x in xs {
                let dx = x as f32 + 0.5 - cx as f32;
                let dy = y as f32 + 0.5 - center_y as f32;
                let coverage = (radius as f32 - dx.hypot(dy)).clamp(0.0, 1.0);
                let alpha = (coverage * 255.0).round() as u32;
                let pixel = &mut pixels[(y * layout.width + x) as usize];
                *pixel = premultiply(*pixel, alpha);
            }
        }
    }
}

fn premultiply(pixel: u32, alpha: u32) -> u32 {
    let channel = |shift: u32| (((pixel >> shift) & 0xff) * alpha + 127) / 255;
    (alpha << 24) | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounded_clip_preserves_top_center_and_caption_bottom() {
        let corners = Bounds {
            left: 0,
            top: 0,
            right: 40,
            bottom: 60,
        };
        let layout = Layout {
            width: 40,
            height: 20,
            buttons: [corners; 3],
            icon: None,
            corners,
            radius: 8,
            dpi: 96,
            maximized: false,
        };
        let mut pixels = vec![0xffff_ffff; 800];
        mask_corners(&mut pixels, &layout);
        assert_eq!(pixels[0], 0);
        assert_eq!(pixels[39], 0);
        assert_eq!(pixels[20], 0xffff_ffff);
        assert_eq!(pixels[799], 0xffff_ffff);
        assert!(
            pixels[..8]
                .iter()
                .any(|pixel| *pixel > 0 && *pixel < 0xffff_ffff)
        );
    }

    #[test]
    fn screen_clip_uses_exclusive_bounds_at_negative_coordinates() {
        let screen = Bounds {
            left: -100,
            top: -40,
            right: 30,
            bottom: -10,
        };
        let frame = Bounds {
            left: -90,
            top: -80,
            right: 0,
            bottom: 300,
        };
        let clipped = screen.intersection(frame.inset(1));
        assert_eq!((clipped.left, clipped.right), (-89, -1));
        assert!(clipped.contains(POINT { x: -89, y: -11 }));
        assert!(!clipped.contains(POINT { x: -1, y: -11 }));
        assert!(!clipped.contains(POINT { x: -89, y: -10 }));
        assert_eq!(clipped.relative_to(screen).left, 11);
    }
}
