//! Pointer, buttons and wheel.
use super::Shown;
use eframe::egui::Ui;

pub const PAGE: super::Page = super::Page {
    id: "mouse",
    title: if cfg!(windows) {
        "Mouse"
    } else {
        "Mouse & touchpad"
    },
    words: "pointer speed cursor wheel scroll buttons primary left right touchpad tap click",
    rows: &[],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    #[cfg(target_os = "linux")]
    shown.options(ui);
    #[cfg(not(target_os = "linux"))]
    shown.system(ui, crate::system_controls::Section::Mouse);
}
