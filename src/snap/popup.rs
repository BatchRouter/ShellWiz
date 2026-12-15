use std::cell::Cell;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::Once;

use eframe::egui::{Color32, ColorImage};
use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt,
    CLIP_DEFAULT_PRECIS, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    CreatePen, CreateRoundRectRgn, CreateSolidBrush, DEFAULT_CHARSET, DEFAULT_PITCH,
    DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE,
    DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GdiFlush, GetStockObject,
    HDC, HRGN, InvalidateRect, NULL_PEN, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, PtInRegion,
    RoundRect, SRCCOPY, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT,
    VK_SPACE, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow, GWL_EXSTYLE, GWLP_USERDATA,
    GetWindowLongPtrW, GetWindowLongW, HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, LoadCursorW,
    RegisterClassW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOOWNERZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowLongW, SetWindowPos,
    ShowWindow, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONUP,
    WM_MOUSEMOVE, WM_NCCREATE, WM_NCHITTEST, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows_sys::core::{PCWSTR, w};
use wiz_ui::{Palette, Product, palette::blend, theme};

use super::{Command, Monitor, height, layout_rect, scaled, width};

const CLASS: PCWSTR = w!("ShellWizSnapPicker");
const WM_MOUSELEAVE: u32 = 0x02a3;
const OPTIONS: [(Command, &str); 13] = [
    (Command::Left, "Left half"),
    (Command::Right, "Right half"),
    (Command::WideLeft, "Left ⅔"),
    (Command::WideRight, "Right ⅔"),
    (Command::Maximize, "Maximize"),
    (Command::TopLeft, "Top left"),
    (Command::TopRight, "Top right"),
    (Command::BottomLeft, "Bottom left"),
    (Command::BottomRight, "Bottom right"),
    (Command::Restore, "Restore"),
    (Command::LeftThird, "Left third"),
    (Command::CenterThird, "Center third"),
    (Command::RightThird, "Right third"),
];

const PANEL_CORNERS: i32 = 26;

fn gdi_color(color: Color32) -> COLORREF {
    u32::from(color.r()) | (u32::from(color.g()) << 8) | (u32::from(color.b()) << 16)
}

#[derive(Clone, Copy)]
pub(super) enum Event {
    Choose(Command),
    Close,
}

pub(super) struct Popup {
    hwnd: HWND,
    state: Box<State>,
    bounds: RECT,
}

struct State {
    manual: Cell<bool>,
    restore: Cell<bool>,
    active: Cell<bool>,
    layout: Cell<Layout>,
    palette: Cell<Palette>,
    selection: Cell<Option<usize>>,
    event: Cell<Option<Event>>,
}

impl State {
    fn new(layout: Layout) -> Self {
        Self {
            manual: Cell::new(false),
            restore: Cell::new(false),
            active: Cell::new(false),
            layout: Cell::new(layout),
            palette: Cell::new(theme::current(Product::ShellWiz)),
            selection: Cell::new(None),
            event: Cell::new(None),
        }
    }
}

#[derive(Clone, Copy)]
struct Layout {
    width: i32,
    height: i32,
    dpi: i32,
    columns: usize,
    rows: usize,
    header: i32,
    pitch: i32,
}

impl Layout {
    fn new(available_width: i32, available_height: i32, dpi: i32) -> Self {
        let width = available_width.min(scaled(564, dpi)).max(1);
        let columns = ((width - scaled(18, dpi)) / scaled(95, dpi)).clamp(2, 5) as usize;
        let rows = OPTIONS.len().div_ceil(columns);
        let header = scaled(46, dpi).min((available_height / 4).max(1));
        let footer = scaled(11, dpi).min((available_height / 12).max(1));
        let pitch = ((available_height - header - footer) / rows as i32).clamp(1, scaled(60, dpi));
        Self {
            width,
            height: header + rows as i32 * pitch + footer,
            dpi,
            columns,
            rows,
            header,
            pitch,
        }
    }

    fn cell(self, index: usize) -> RECT {
        let padding = scaled(12, self.dpi).min(self.width / 8);
        let gap = scaled(6, self.dpi).min(self.width / 20);
        let columns = self.columns as i32;
        let tiles = (self.width - 2 * padding - (columns - 1) * gap).max(0);
        let column = (index % self.columns) as i32;
        let left = padding + column * gap + tiles * column / columns;
        let right = padding + column * gap + tiles * (column + 1) / columns;
        let top = self.header + (index / self.columns) as i32 * self.pitch;
        RECT {
            left,
            top,
            right,
            bottom: top + (self.pitch - scaled(6, self.dpi)).max(1),
        }
    }

    fn at(self, point: POINT, restore: bool) -> Option<usize> {
        (0..OPTIONS.len()).find(|&index| {
            let rect = self.cell(index);
            point.x >= rect.left
                && point.x < rect.right
                && point.y >= rect.top
                && point.y < rect.bottom
                && enabled(index, restore)
        })
    }

    fn navigate(self, current: Option<usize>, key: u16, restore: bool) -> usize {
        let Some(current) = current.filter(|&index| enabled(index, restore)) else {
            return 0;
        };
        let step = if matches!(key, VK_LEFT | VK_UP) {
            -1
        } else {
            1
        };
        if matches!(key, VK_LEFT | VK_RIGHT) {
            let count = OPTIONS.len() as i32;
            (1..=count)
                .map(|distance| (current as i32 + distance * step).rem_euclid(count) as usize)
                .find(|&index| enabled(index, restore))
                .unwrap_or(current)
        } else {
            let column = current % self.columns;
            let row = (current / self.columns) as i32;
            let rows = self.rows as i32;
            (1..=rows)
                .map(|distance| (row + distance * step).rem_euclid(rows) as usize)
                .map(|row| row * self.columns + column)
                .find(|&index| enabled(index, restore))
                .unwrap_or(current)
        }
    }
}

fn enabled(index: usize, restore: bool) -> bool {
    OPTIONS
        .get(index)
        .is_some_and(|(command, _)| restore || *command != Command::Restore)
}

impl Popup {
    pub(super) fn new() -> Result<Self, String> {
        static REGISTER: Once = Once::new();
        let instance = unsafe { GetModuleHandleW(null()) };
        REGISTER.call_once(|| unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassW(&class);
        });
        let state = Box::new(State::new(Layout::new(564, 300, 96)));
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                CLASS,
                w!("ShellWiz Snap"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                (&*state as *const State).cast(),
            )
        };
        if hwnd.is_null() {
            return Err("ShellWiz could not open the snap picker.".into());
        }
        Ok(Self {
            hwnd,
            state,
            bounds: RECT::default(),
        })
    }

    pub(super) fn show(
        &mut self,
        monitor: Monitor,
        manual: bool,
        restore: bool,
    ) -> Result<(), String> {
        let dpi = monitor.dpi;
        let layout = Layout::new(
            width(monitor.work) - scaled(12, dpi),
            height(monitor.work) - scaled(14, dpi),
            dpi,
        );
        let x = monitor.work.left + (width(monitor.work) - layout.width) / 2;
        let y = monitor.work.top + scaled(7, dpi);
        self.state.active.set(false);
        self.state.manual.set(manual);
        self.state.restore.set(restore);
        self.state.layout.set(layout);
        self.state.palette.set(theme::current(Product::ShellWiz));
        self.state.selection.set(manual.then_some(0));
        self.state.event.set(None);
        self.bounds = RECT {
            left: x,
            top: y,
            right: x + layout.width,
            bottom: y + layout.height,
        };
        unsafe {
            let style = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
            let style = if manual {
                style & !WS_EX_NOACTIVATE
            } else {
                style | WS_EX_NOACTIVATE
            };
            SetWindowLongW(self.hwnd, GWL_EXSTYLE, style as i32);
            if SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                layout.width,
                layout.height,
                SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            ) == 0
            {
                return Err("Windows could not position the snap picker.".into());
            }
            let region = panel_region(layout);
            if !region.is_null() && SetWindowRgn(self.hwnd, region, 1) == 0 {
                DeleteObject(region);
            }
            ShowWindow(self.hwnd, if manual { SW_SHOW } else { SW_SHOWNOACTIVATE });
            if manual {
                SetForegroundWindow(self.hwnd);
            }
            InvalidateRect(self.hwnd, null(), 0);
        }
        Ok(())
    }

    pub(super) fn hide(&self) {
        self.state.active.set(false);
        self.state.manual.set(false);
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    pub(super) fn take_event(&self) -> Option<Event> {
        self.state.event.take()
    }

    pub(super) fn refresh_palette(&self) {
        let palette = theme::current(Product::ShellWiz);
        if self.state.palette.replace(palette) != palette {
            unsafe { InvalidateRect(self.hwnd, null(), 0) };
        }
    }

    pub(super) fn bottom(&self) -> i32 {
        self.bounds.bottom
    }

    fn index_at(&self, point: POINT) -> Option<usize> {
        let point = POINT {
            x: point.x - self.bounds.left,
            y: point.y - self.bounds.top,
        };
        self.state.layout.get().at(point, self.state.restore.get())
    }

    pub(super) fn command_at(&self, point: POINT) -> Option<Command> {
        self.index_at(point).map(|index| OPTIONS[index].0)
    }

    pub(super) fn highlight_at(&self, point: POINT) {
        select(self.hwnd, &self.state, self.index_at(point));
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.hwnd) };
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let create = unsafe { &*(lparam as *const CREATESTRUCTW) };
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize) };
        return 1;
    }
    let pointer = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const State;
    let Some(state) = (unsafe { pointer.as_ref() }) else {
        return unsafe { DefWindowProcW(hwnd, message, wparam, lparam) };
    };

    match message {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint(hwnd, state);
            0
        }
        WM_NCHITTEST if !state.manual.get() => HTTRANSPARENT as LRESULT,
        WM_ACTIVATE => {
            let is_active = u32::from(wparam as u16) != WA_INACTIVE;
            if state.active.replace(is_active)
                && !is_active
                && state.manual.get()
                && state.event.get().is_none()
            {
                state.event.set(Some(Event::Close));
            }
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
        WM_CLOSE => {
            state.event.set(Some(Event::Close));
            0
        }
        WM_MOUSEMOVE if state.manual.get() => {
            select(
                hwnd,
                state,
                state
                    .layout
                    .get()
                    .at(client_point(lparam), state.restore.get()),
            );
            let mut tracking = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            unsafe { TrackMouseEvent(&mut tracking) };
            0
        }
        WM_MOUSELEAVE if state.manual.get() => {
            select(hwnd, state, None);
            0
        }
        WM_LBUTTONUP if state.manual.get() => {
            if let Some(index) = state
                .layout
                .get()
                .at(client_point(lparam), state.restore.get())
            {
                state.event.set(Some(Event::Choose(OPTIONS[index].0)));
            }
            0
        }
        WM_KEYDOWN if state.manual.get() => {
            let key = wparam as u16;
            match key {
                VK_ESCAPE => state.event.set(Some(Event::Close)),
                VK_RETURN | VK_SPACE => {
                    if let Some(index) = state.selection.get() {
                        state.event.set(Some(Event::Choose(OPTIONS[index].0)));
                    }
                }
                VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN => {
                    let index = state.layout.get().navigate(
                        state.selection.get(),
                        key,
                        state.restore.get(),
                    );
                    select(hwnd, state, Some(index));
                }
                _ => {}
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
    }
}

fn client_point(lparam: LPARAM) -> POINT {
    POINT {
        x: i32::from(lparam as i16),
        y: i32::from((lparam >> 16) as i16),
    }
}

fn select(hwnd: HWND, state: &State, choice: Option<usize>) {
    if state.selection.replace(choice) != choice {
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
}

fn paint(hwnd: HWND, state: &State) {
    let mut paint = PAINTSTRUCT::default();
    let dc = unsafe { BeginPaint(hwnd, &mut paint) };
    if dc.is_null() {
        return;
    }
    let layout = state.layout.get();
    unsafe {
        let back = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, layout.width.max(1), layout.height.max(1));
        if !back.is_null() && !bitmap.is_null() {
            let before = SelectObject(back, bitmap);
            draw(back, state, layout);
            BitBlt(dc, 0, 0, layout.width, layout.height, back, 0, 0, SRCCOPY);
            SelectObject(back, before);
        } else {
            draw(dc, state, layout);
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        if !back.is_null() {
            DeleteDC(back);
        }
        EndPaint(hwnd, &paint);
    }
}

fn panel_region(layout: Layout) -> HRGN {
    let corners = scaled(PANEL_CORNERS, layout.dpi)
        .min(layout.width)
        .min(layout.height);
    unsafe { CreateRoundRectRgn(0, 0, layout.width, layout.height, corners, corners) }
}

pub(super) fn render_probe() -> Result<ColorImage, String> {
    let layout = Layout::new(564, 300, 96);
    let state = State::new(layout);
    state.manual.set(true);
    state.restore.set(true);
    state.selection.set(
        OPTIONS
            .iter()
            .position(|(command, _)| *command == Command::CenterThird),
    );
    let dc = unsafe { CreateCompatibleDC(null_mut()) };
    if dc.is_null() {
        return Err("Could not allocate the snap picker’s memory device context.".into());
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: layout.width,
            biHeight: -layout.height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    let bitmap = unsafe { CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    let image = if bitmap.is_null() || bits.is_null() {
        None
    } else {
        let previous = unsafe { SelectObject(dc, bitmap) };
        if previous.is_null() || previous as isize == -1 {
            None
        } else {
            draw(dc, &state, layout);
            unsafe { GdiFlush() };
            let size = [layout.width as usize, layout.height as usize];
            let bgra =
                unsafe { std::slice::from_raw_parts(bits.cast::<u8>(), size[0] * size[1] * 4) };
            let region = panel_region(layout);
            let corners = (scaled(PANEL_CORNERS, layout.dpi) + 1) / 2;
            let rgba: Vec<_> = bgra
                .as_chunks::<4>()
                .0
                .iter()
                .enumerate()
                .flat_map(|(index, pixel)| {
                    let x = (index % size[0]) as i32;
                    let y = (index / size[0]) as i32;
                    let corner = (x < corners || x >= layout.width - corners)
                        && (y < corners || y >= layout.height - corners);
                    let z = if corner
                        && !region.is_null()
                        && unsafe { PtInRegion(region, x, y) } == 0
                    {
                        0
                    } else {
                        255
                    };
                    [pixel[2], pixel[1], pixel[0], z]
                })
                .collect();
            if !region.is_null() {
                unsafe { DeleteObject(region) };
            }
            unsafe { SelectObject(dc, previous) };
            Some(ColorImage::from_rgba_unmultiplied(size, &rgba))
        }
    };
    unsafe {
        DeleteDC(dc);
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
    }
    image.ok_or_else(|| "Could not render the snap picker’s offscreen bitmap.".into())
}

fn draw(dc: HDC, state: &State, layout: Layout) {
    let px = |value| scaled(value, layout.dpi);
    let palette = state.palette.get();
    let outer = RECT {
        left: 0,
        top: 0,
        right: layout.width,
        bottom: layout.height,
    };
    solid(dc, outer, palette.bg);
    rounded(
        dc,
        outer,
        px(PANEL_CORNERS),
        palette.panel,
        Some(palette.line),
    );
    let header = RECT {
        left: px(16),
        top: px(6),
        right: layout.width - px(16),
        bottom: (layout.header - px(7)).max(px(6)),
    };
    unsafe { SetBkMode(dc, TRANSPARENT as i32) };
    text(
        dc,
        header,
        "Snap layouts",
        px(17),
        650,
        palette.text,
        DT_LEFT,
    );
    if width(header) >= px(240) {
        text(
            dc,
            header,
            if state.manual.get() {
                "Arrow keys · Enter"
            } else {
                "Drop to snap"
            },
            px(12),
            400,
            palette.muted,
            DT_RIGHT,
        );
    }
    let rule = header.bottom + px(1);
    solid(
        dc,
        RECT {
            top: rule,
            bottom: rule + 1,
            ..header
        },
        palette.line,
    );

    for (index, (command, label)) in OPTIONS.iter().enumerate() {
        let rect = layout.cell(index);
        let enabled = enabled(index, state.restore.get());
        let selected = state.selection.get() == Some(index) && enabled;
        let tile = if selected {
            palette.active
        } else if enabled {
            palette.surface
        } else {
            blend(palette.panel, palette.surface, 0.48)
        };
        let stroke = if selected {
            palette.accent
        } else {
            palette.line
        };
        rounded(dc, rect, px(14), tile, Some(stroke));

        let (diagram, caption) = tile_content(rect, layout.dpi);
        let outline = if selected {
            palette.accent
        } else if enabled {
            blend(palette.line, palette.muted, 0.64)
        } else {
            palette.line
        };
        let zone = blend(
            palette.bg,
            palette.accent,
            if selected { 0.90 } else { 0.61 },
        );
        diagram_icon(dc, diagram, *command, layout.dpi, palette.bg, outline, zone);
        text(
            dc,
            caption,
            label,
            px(12),
            if selected { 650 } else { 550 },
            if enabled {
                palette.text
            } else {
                blend(tile, palette.muted, 0.62)
            },
            DT_CENTER,
        );
    }
}

fn tile_content(rect: RECT, dpi: i32) -> (RECT, RECT) {
    let label_height = scaled(19, dpi).min(height(rect) * 2 / 5);
    let label_bottom = rect.bottom - scaled(3, dpi).min(height(rect) / 7);
    let caption = RECT {
        left: rect.left + scaled(4, dpi).min(width(rect) / 5),
        top: label_bottom - label_height,
        right: rect.right - scaled(4, dpi).min(width(rect) / 5),
        bottom: label_bottom,
    };
    let gap = scaled(4, dpi).min((caption.top - rect.top) / 6);
    let diagram_height = scaled(27, dpi)
        .min(caption.top - rect.top - 2 * gap)
        .min(width(caption) * 3 / 5);
    let diagram_width = diagram_height * 5 / 3;
    let left = rect.left + (width(rect) - diagram_width) / 2;
    let top = rect.top + (caption.top - rect.top - diagram_height - gap) / 2;
    let diagram = RECT {
        left,
        top,
        right: left + diagram_width,
        bottom: top + diagram_height,
    };
    (diagram, caption)
}

fn diagram_icon(
    dc: HDC,
    rect: RECT,
    command: Command,
    dpi: i32,
    face: Color32,
    outline: Color32,
    zone_fill: Color32,
) {
    let corners = scaled(10, dpi);
    if command == Command::Restore {
        let shift = scaled(5, dpi).min(height(rect) / 3);
        rounded(
            dc,
            RECT {
                left: rect.left + shift,
                bottom: rect.bottom - shift,
                ..rect
            },
            corners,
            face,
            Some(outline),
        );
        let front = RECT {
            top: rect.top + shift,
            right: rect.right - shift,
            ..rect
        };
        rounded(dc, front, corners, face, Some(outline));
    } else {
        rounded(dc, rect, corners, face, Some(outline));
        let margin = scaled(3, dpi).min(height(rect) / 4).min(width(rect) / 5);
        let inside = RECT {
            left: rect.left + margin,
            top: rect.top + margin,
            right: rect.right - margin,
            bottom: rect.bottom - margin,
        };
        if let Some(zone) = layout_rect(command, inside) {
            rounded(dc, zone, scaled(7, dpi), zone_fill, None);
        }
    }
}

fn rounded(dc: HDC, rect: RECT, corners: i32, fill: Color32, border: Option<Color32>) {
    let corners = corners.min(width(rect)).min(height(rect));
    if corners <= 0 {
        return;
    }
    unsafe {
        let brush = CreateSolidBrush(gdi_color(fill));
        let pen = border.map_or_else(
            || GetStockObject(NULL_PEN),
            |border| CreatePen(PS_SOLID, 1, gdi_color(border)),
        );
        if !brush.is_null() && !pen.is_null() {
            let old_brush = SelectObject(dc, brush);
            let old_pen = SelectObject(dc, pen);
            RoundRect(
                dc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                corners,
                corners,
            );
            SelectObject(dc, old_pen);
            SelectObject(dc, old_brush);
        }
        if border.is_some() && !pen.is_null() {
            DeleteObject(pen);
        }
        if !brush.is_null() {
            DeleteObject(brush);
        }
    }
}

fn solid(dc: HDC, rect: RECT, color: Color32) {
    unsafe {
        let brush = CreateSolidBrush(gdi_color(color));
        if !brush.is_null() {
            FillRect(dc, &rect, brush);
            DeleteObject(brush);
        }
    }
}

fn text(
    dc: HDC,
    mut rect: RECT,
    text: &str,
    size: i32,
    weight: i32,
    color: Color32,
    alignment: u32,
) {
    let wide: Vec<u16> = text.encode_utf16().collect();
    unsafe {
        let font = CreateFontW(
            -size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            u32::from(DEFAULT_CHARSET),
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            u32::from(ANTIALIASED_QUALITY),
            u32::from(DEFAULT_PITCH),
            w!("Segoe UI"),
        );
        let old_font = (!font.is_null()).then(|| SelectObject(dc, font));
        SetTextColor(dc, gdi_color(color));
        DrawTextW(
            dc,
            wide.as_ptr(),
            wide.len() as i32,
            &mut rect,
            alignment | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        if let Some(old_font) = old_font {
            SelectObject(dc, old_font);
            DeleteObject(font);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_respects_gutters_and_disabled_restore_tile() {
        let layout = Layout::new(448, 450, 96);
        let center = |rect: RECT| POINT {
            x: (rect.left + rect.right) / 2,
            y: (rect.top + rect.bottom) / 2,
        };
        assert_eq!(layout.at(center(layout.cell(0)), true), Some(0));
        let restore = OPTIONS
            .iter()
            .position(|(command, _)| *command == Command::Restore)
            .unwrap();
        assert_eq!(layout.at(center(layout.cell(restore)), true), Some(restore));
        assert_eq!(layout.at(center(layout.cell(restore)), false), None);
        assert_eq!(
            layout.at(
                POINT {
                    x: layout.cell(0).right + 1,
                    y: 55
                },
                true
            ),
            None
        );
        assert_eq!(
            layout.at(center(layout.cell(OPTIONS.len() - 1)), false),
            Some(OPTIONS.len() - 1)
        );
    }

    #[test]
    fn arrow_navigation_wraps_and_skips_empty_or_disabled_cells() {
        let layout = Layout::new(564, 450, 96);
        assert_eq!((layout.columns, layout.rows), (5, 3));
        assert_eq!(layout.navigate(Some(12), VK_RIGHT, false), 0);
        assert_eq!(layout.navigate(Some(0), VK_LEFT, false), 12);
        assert_eq!(layout.navigate(Some(8), VK_RIGHT, false), 10);
        assert_eq!(layout.navigate(Some(8), VK_DOWN, false), 3);
        assert_eq!(layout.navigate(Some(3), VK_UP, false), 8);
        assert_eq!(layout.navigate(Some(10), VK_DOWN, false), 0);
        assert_eq!(layout.navigate(Some(4), VK_DOWN, true), 9);
    }

    #[test]
    fn narrow_picker_reflows_without_losing_tiles() {
        let layout = Layout::new(319, 245, 96);
        assert_eq!((layout.columns, layout.rows), (3, 5));
        assert!(layout.height <= 245);
        assert!(layout.cell(11).right < layout.width);
        assert!(layout.cell(12).bottom < layout.height);
        assert_eq!(layout.navigate(Some(11), VK_DOWN, false), 2);
    }

    #[test]
    fn miniatures_and_labels_fit_without_overlap_at_different_scales() {
        for (width, height, dpi) in [(564, 300, 96), (319, 245, 96), (1000, 900, 192)] {
            let layout = Layout::new(width, height, dpi);
            let tile = layout.cell(0);
            let (miniature, label) = tile_content(tile, dpi);
            assert!(miniature.left > tile.left && miniature.right < tile.right);
            assert!(miniature.top >= tile.top && miniature.bottom < label.top);
            assert!(label.bottom < tile.bottom);
            assert!(super::width(miniature) > super::height(miniature));
        }
    }
}
