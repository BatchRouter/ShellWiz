//! Reversible window styling. Only this process's overlays receive style writes.
//! The application below them continues to own all input and system commands.
mod detect;
mod outline;
pub(crate) mod probe;
use crate::pages::window_style::{self as settings, Settings};
mod skin;

use detect::Candidate;
use eframe::egui;
use std::{
    collections::{HashMap, HashSet},
    ptr::null_mut,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM},
    System::Threading::CreateMutexW,
    UI::WindowsAndMessaging::*,
};
use wiz_ui::{Palette, Product};

fn high_contrast() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut state = HIGHCONTRASTW {
        cbSize: size,
        ..Default::default()
    };
    // A failed query should leave the original Windows colors in place.
    unsafe {
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, (&raw mut state).cast(), 0) == 0
            || state.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}

/// Follow the primary desktop only while at least one style is enabled.
/// Dropping the worker also removes every window it created.
#[derive(Default)]
pub(crate) struct Styling {
    runtime: Option<Runtime>,
}

impl Styling {
    pub(crate) fn follow(&mut self, ctx: &egui::Context, settings: &Settings) {
        if !settings.enabled() {
            self.runtime = None;
            return;
        }
        if self.runtime.is_none() {
            match Runtime::start() {
                Ok(runtime) => self.runtime = Some(runtime),
                Err(error) => {
                    shellwiz::log(&error);
                    return;
                }
            }
        }
        if let Some(runtime) = &mut self.runtime {
            runtime.sync(settings, wiz_ui::palette(ctx));
        }
    }
}

#[derive(Default)]
struct Layers {
    outline: Option<outline::Outline>,
    skin: Option<skin::Skin>,
}

impl Layers {
    fn draw(
        &mut self,
        candidate: &Candidate,
        settings: &Settings,
        palette: &Palette,
        focused: bool,
    ) {
        if settings.excluded(&candidate.exe) {
            *self = Self::default();
            return;
        }
        if settings.borders && !candidate.maximized {
            if self.outline.is_none() {
                self.outline = outline::Outline::new(candidate);
            }
            if self.outline.as_mut().is_some_and(|o| {
                !o.update(
                    candidate,
                    if focused {
                        palette.accent
                    } else {
                        palette.line
                    },
                )
            }) {
                self.outline = None;
            }
        } else {
            self.outline = None;
        }
        if settings.captions {
            if self.skin.is_none() {
                self.skin = skin::Skin::new(candidate);
            }
            if self
                .skin
                .as_mut()
                .is_some_and(|s| !s.update(candidate, palette, focused))
            {
                self.skin = None;
            }
        } else {
            self.skin = None;
        }
    }

    fn visible(&self) -> bool {
        self.outline.is_some() || self.skin.is_some()
    }
}

// Expensive desktop eligibility and bounded foreign-window queries never run
// on either the taskbar thread or the thread that positions the visual layers.
fn scan() -> Vec<Candidate> {
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> i32 {
        // SAFETY: EnumWindows runs synchronously, with exclusive access to this Vec.
        let windows = unsafe { &mut *(data as *mut Vec<isize>) };
        if unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 } {
            windows.push(hwnd as isize);
        }
        1
    }
    let mut windows: Vec<isize> = Vec::new();
    if unsafe { EnumWindows(Some(collect), (&mut windows as *mut Vec<isize>) as LPARAM) } == 0 {
        return Vec::new();
    }
    windows.into_iter().filter_map(detect::detect).collect()
}

#[derive(Clone, PartialEq, Eq)]
struct Config {
    settings: Settings,
    palette: Palette,
}

struct Runtime {
    config: Arc<Mutex<Option<Config>>>,
    count: Arc<AtomicUsize>,
    worker: Option<thread::JoinHandle<()>>,
    last: Option<Config>,
}

impl Runtime {
    fn start() -> Result<Self, String> {
        let config = Arc::new(Mutex::new(None));
        let count = Arc::new(AtomicUsize::new(0));
        let shared = config.clone();
        let stats = count.clone();
        let worker = thread::Builder::new()
            .name("Wiz window styles".into())
            .spawn(move || {
                // Initial settings are supplied on the first frame.
                thread::park();
                run(shared, &stats);
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            config,
            count,
            worker: Some(worker),
            last: None,
        })
    }

    fn sync(&mut self, settings: &Settings, palette: Palette) {
        if self
            .last
            .as_ref()
            .is_some_and(|c| c.settings == *settings && c.palette == palette)
        {
            return;
        }
        let config = Config {
            settings: settings.clone(),
            palette,
        };
        self.last = Some(config.clone());
        if let Ok(mut shared) = self.config.lock() {
            *shared = Some(config);
        }
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        if let Ok(mut config) = self.config.lock() {
            *config = None;
        }
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

fn pump() {
    // SAFETY: all HWNDs are non-activating and owned by this thread.
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

struct Lease(windows_sys::Win32::Foundation::HANDLE);
impl Lease {
    fn claim() -> Option<Self> {
        // Exactly one set of layers when the standalone panel and taskbar coexist.
        let handle = unsafe {
            CreateMutexW(
                null_mut(),
                0,
                windows_sys::core::w!("Local\\ShellWiz.WindowStyle.1"),
            )
        };
        if handle.is_null() {
            return None;
        }
        let guard = Self(handle);
        (unsafe { GetLastError() } != ERROR_ALREADY_EXISTS).then_some(guard)
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn run(config: Arc<Mutex<Option<Config>>>, count: &AtomicUsize) {
    let (wake, requests) = mpsc::sync_channel::<()>(0);
    let (tx, updates) = mpsc::channel();
    if thread::Builder::new()
        .name("Wiz caption checks".into())
        .spawn(move || {
            while let Ok(()) = requests.recv() {
                if tx.send(scan()).is_err() {
                    break;
                }
            }
        })
        .is_err()
    {
        return;
    }
    let mut lease = None;
    let mut windows: HashMap<isize, (Candidate, Layers)> = HashMap::new();
    let mut next_scan = Instant::now();
    let mut contrast = true;
    let mut next_contrast = Instant::now();
    let mut completed = Instant::now();
    let mut last_focus = 0;
    loop {
        pump();
        let Some(cfg) = config.lock().ok().and_then(|cfg| cfg.clone()) else {
            break;
        };
        let now = Instant::now();
        if !cfg.settings.enabled() {
            windows.clear();
            lease = None;
            count.store(0, Ordering::Relaxed);
            while updates.try_recv().is_ok() {}
            thread::park();
            continue;
        }
        if lease.is_none() {
            lease = Lease::claim();
            if lease.is_none() {
                count.store(usize::MAX, Ordering::Relaxed);
                thread::park_timeout(Duration::from_millis(650));
                continue;
            }
        }
        if now >= next_contrast {
            contrast = high_contrast();
            next_contrast = now + Duration::from_millis(500);
        }
        if contrast {
            windows.clear();
            count.store(0, Ordering::Relaxed);
            while updates.try_recv().is_ok() {}
            thread::park_timeout(Duration::from_millis(200));
            continue;
        }
        let foreground = unsafe { GetForegroundWindow() } as isize;
        if foreground != last_focus {
            last_focus = foreground;
            next_scan = now;
        }
        if let Ok(candidates) = updates.try_recv() {
            completed = now;
            let mut found = HashSet::new();
            for mut candidate in candidates {
                if cfg.settings.excluded(&candidate.exe) || !detect::refresh(&mut candidate) {
                    continue;
                }
                let hwnd = candidate.hwnd;
                found.insert(hwnd);
                let layers = windows
                    .remove(&hwnd)
                    .filter(|(old, _)| old.pid == candidate.pid)
                    .map(|(_, layers)| layers)
                    .unwrap_or_default();
                windows.insert(hwnd, (candidate, layers));
            }
            windows.retain(|hwnd, _| found.contains(hwnd));
        }
        if now.duration_since(completed) > Duration::from_secs(3) {
            windows.clear();
        }
        windows.retain(|&hwnd, (candidate, layers)| {
            if !detect::refresh(candidate) || cfg.settings.excluded(&candidate.exe) {
                next_scan = now;
                return false;
            }
            layers.draw(candidate, &cfg.settings, &cfg.palette, foreground == hwnd);
            true
        });
        if now >= next_scan && wake.try_send(()).is_ok() {
            next_scan = now + Duration::from_millis(750);
        }
        count.store(
            windows.values().filter(|(_, l)| l.visible()).count(),
            Ordering::Relaxed,
        );
        thread::park_timeout(Duration::from_millis(if windows.is_empty() {
            90
        } else {
            20
        }));
    }
    drop(windows);
    drop(lease);
}

pub(crate) fn preview() -> Result<(), String> {
    crate::native::init_dpi();
    wiz_ui::start::open(
        "ShellWiz · Window styling",
        eframe::NativeOptions {
            viewport: wiz_ui::frameless(egui::ViewportBuilder::default())
                .with_icon(crate::art::icon())
                .with_inner_size([548., 490.])
                .with_min_inner_size([380., 360.]),
            centered: true,
            persist_window: false,
            ..Default::default()
        },
        Box::new(|cc| {
            shellwiz::configure_ui(&cc.egui_ctx, false);
            Ok(Box::new(Panel {
                runtime: Runtime::start().map_err(std::io::Error::other)?,
                prefs: settings::Profile::new(&cc.egui_ctx, true),
            }))
        }),
    )
}

struct Panel {
    runtime: Runtime,
    prefs: settings::Profile,
}

impl eframe::App for Panel {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.prefs.refresh();
        self.runtime.sync(&self.prefs.current, wiz_ui::palette(ctx));
        if ctx.input(|input| input.viewport().minimized) != Some(true) {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let p = wiz_ui::palette(&ctx);
        wiz_ui::Header::new(Product::ShellWiz)
            .title("Window styling")
            .window()
            .show_inside(ui, |_| {});
        egui::Panel::bottom("style_status")
            .frame(egui::Frame::new().fill(p.panel).inner_margin(14))
            .show_inside(ui, |ui| {
                let count = self.runtime.count.load(Ordering::Relaxed);
                let label = match count {
                    usize::MAX => "Managed by another ShellWiz window".to_owned(),
                    _ if high_contrast() => "Paused for Windows high contrast".to_owned(),
                    _ if !self.prefs.current.enabled() => "Window styling off".to_owned(),
                    0 => "Waiting for a standard Windows app".to_owned(),
                    1 => "Styling 1 window".to_owned(),
                    n => format!("Styling {n} windows"),
                };
                ui.label(egui::RichText::new(label).color(p.accent));
                ui.label(
                    egui::RichText::new(
                        "Turn both options off to stop styling everywhere. Your choices are saved.",
                    )
                    .size(12.)
                    .color(p.muted),
                );
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(p.bg).inner_margin(16))
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    settings::controls(ui, &mut self.prefs.current, true)
                });
            });
    }
}

fn exercise(standard: isize, custom: isize) -> Result<(), String> {
    let candidate = detect::detect_probe(standard).ok_or("Native caption not recognized")?;
    if detect::detect_probe(custom).is_some() {
        return Err("Client-drawn header was mistaken for a native caption".into());
    }
    let before = unsafe { GetForegroundWindow() };
    let mut layers = Layers::default();
    let palette = Product::ShellWiz.palette();
    layers.draw(&candidate, &Settings::default(), &palette, true);
    if layers.visible() {
        return Err("Window styling must be off by default".into());
    }
    let mut options = Settings {
        borders: true,
        captions: true,
        ..Default::default()
    };
    layers.draw(&candidate, &options, &palette, true);
    pump();
    let border = layers.outline.as_ref().ok_or("No outline created")?.hwnd() as HWND;
    let caption = layers
        .skin
        .as_ref()
        .ok_or("No title overlay created")?
        .hwnd() as HWND;
    for window in [border, caption] {
        let flags = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
        let required = WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        if flags & required != required
            || flags & WS_EX_TOPMOST != 0
            || unsafe { IsWindowVisible(window) } == 0
        {
            return Err(
                "The window style overlay could block input or float above unrelated apps".into(),
            );
        }
    }
    if before != unsafe { GetForegroundWindow() } {
        return Err("Overlay took focus".into());
    }
    options.captions = false;
    layers.draw(&candidate, &options, &palette, false);
    if unsafe { IsWindow(caption) != 0 || IsWindow(border) == 0 } {
        return Err("Caption did not detach independently".into());
    }
    options.borders = false;
    layers.draw(&candidate, &options, &palette, false);
    if layers.visible()
        || unsafe {
            IsWindow(border) != 0
                || IsWindow(standard as HWND) == 0
                || IsWindow(custom as HWND) == 0
        }
    {
        return Err("Overlay cleanup failed".into());
    }
    shellwiz::log(
        "PASS classic caption and outline, custom frame bypass, input transparency, focus and independent removal.",
    );
    Ok(())
}
