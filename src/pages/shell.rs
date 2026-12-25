//! Which taskbar runs, and when it starts.
use super::Shown;
use crate::Action;
use eframe::egui::Ui;

pub const PAGE: super::Page = super::Page {
    id: "shell",
    title: if cfg!(windows) {
        "Windows shell"
    } else {
        "Desktop shell"
    },
    words: "replacement explorer overlay taskbar startup sign-in login policy recovery restore",
    rows: &[],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    if crate::replacement::settings(ui, shown.model) {
        shown.action = Some(Action::Session);
    }
    #[cfg(target_os = "linux")]
    shown.options(ui);
}
