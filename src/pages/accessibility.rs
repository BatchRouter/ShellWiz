//! Text, contrast and movement.
use super::Shown;
use eframe::egui::Ui;

pub const PAGE: super::Page = super::Page {
    id: "access",
    title: "Accessibility",
    words: "visual effects high contrast colors black white vision animation font smoothing text cursor motion notification duration caret",
    rows: &["Contrast"],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    super::themes::contrast(ui, shown.model);
    #[cfg(target_os = "linux")]
    shown.options(ui);
    #[cfg(not(target_os = "linux"))]
    shown.system(ui, crate::system_controls::Section::Accessibility);
}
