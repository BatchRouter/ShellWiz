//! Monitors, resolution and night light.
use super::Shown;
use eframe::egui::Ui;

pub const PAGE: super::Page = super::Page {
    id: "display",
    title: "Display",
    words: "screen monitors resolution refresh scaling layout night light warm brightness rotate mirror projector",
    rows: if cfg!(target_os = "linux") {
        &["Resolution", "Refresh rate", "Scale", "Rotation", "Warmth"]
    } else if cfg!(windows) {
        &["Resolution", "Refresh rate", "Warmth"]
    } else {
        &[]
    },
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    #[cfg(target_os = "linux")]
    {
        let monitors = shown.state::<super::monitors::Monitors>();
        monitors.show(ui);
        // The older page is for desktops without the display service.
        if !monitors.available() {
            shown.views.machine.show(ui, shown.id);
        }
        super::night::show(ui, shown);
        shown.options(ui);
    }
    #[cfg(not(target_os = "linux"))]
    {
        shown.views.machine.show(ui, shown.id);
        super::night::show(ui, shown);
    }
}
