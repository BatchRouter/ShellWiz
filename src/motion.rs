//! Whether things move: the person's own choice, and the system's.
#[cfg(target_os = "linux")]
#[path = "linux/motion.rs"]
mod native;
#[cfg(windows)]
mod native {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
    };

    pub fn allowed() -> bool {
        let mut on = 1_i32;
        // SAFETY: this setting is one BOOL, which `on` has room for.
        unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0);
        }
        on != 0
    }

    /// The window is cut to its region, so nothing shows through it.
    pub fn blends() -> bool {
        false
    }
}

use eframe::egui::{Context, Rect, Ui, vec2};
pub use native::{allowed, blends};
use wiz_ui::motion::{self, LENGTH};

/// Call once per frame. `still` is for pictures and checks.
pub fn follow(ctx: &Context, still: bool) {
    let moving = !still && wiz_ui::theme::animations(ctx) && allowed();
    let length = if moving { LENGTH } else { 0. };
    if ctx.global_style().animation_time != length {
        ctx.all_styles_mut(|style| style.animation_time = length);
    }
}

pub fn on(ctx: &Context) -> bool {
    ctx.global_style().animation_time > 0.
}

/// Draws a panel above the taskbar that comes up when `progress` starts over.
pub fn panel<R>(ui: &mut Ui, area: Rect, progress: f32, draw: impl FnOnce(&mut Ui) -> R) -> R {
    if progress < 1. && !blends() {
        // Without this, the panel would come out of a black box.
        ui.painter()
            .rect_filled(area, 12, wiz_ui::palette(ui.ctx()).surface);
    }
    motion::show(ui, progress, vec2(0., 14.), draw)
}
