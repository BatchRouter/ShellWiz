//! Batteries, sleep and the lid.
use super::Shown;
use eframe::egui::Ui;

pub const PAGE: super::Page = super::Page {
    id: "power",
    title: "Power & sleep",
    words: "screen off battery timeout energy idle plugged in monitor plan lid button hibernate shut down dim",
    rows: &[],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    #[cfg(target_os = "linux")]
    {
        shown.state::<super::batteries::Batteries>().show(ui);
        shown.options(ui);
    }
    #[cfg(windows)]
    shown.state::<super::batteries::Batteries>().show(ui);
    #[cfg(not(target_os = "linux"))]
    shown.system(ui, crate::system_controls::Section::Power);
}
