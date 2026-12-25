//! Pages of the system that open outside the settings window.

pub const PAGE: super::Page = super::Page {
    id: "windows",
    title: if cfg!(windows) {
        "Windows settings"
    } else {
        "More tools"
    },
    words: if cfg!(windows) {
        "advanced bluetooth devices printers audio microphone sound input apps default startup notifications privacy security update account time language region vpn proxy wifi hotspot backup"
    } else {
        "app store software sources drivers disks usage snapshot color profile tablet thunderbolt online accounts"
    },
    rows: &[],
    show: |ui, shown| shown.views.machine.show(ui, shown.id),
};
