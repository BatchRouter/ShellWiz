//! Layouts, key repeat and the text cursor.
use super::Shown;
use eframe::egui::Ui;

pub const PAGE: super::Page = super::Page {
    id: "keyboard",
    title: "Keyboard",
    words: "typing layout language input key repeat delay speed caret cursor blink",
    rows: if cfg!(target_os = "linux") {
        &["Each window keeps its own layout"]
    } else {
        &[]
    },
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    #[cfg(target_os = "linux")]
    {
        shown.state::<super::layouts::Layouts>().show(ui);
        shown.options(ui);
    }
    #[cfg(not(target_os = "linux"))]
    shown.system(ui, crate::system_controls::Section::Keyboard);
}
