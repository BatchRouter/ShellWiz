//! Drives and how full they are.

pub const PAGE: super::Page = super::Page {
    id: "storage",
    title: "Storage",
    words: "disk space drives filesystem free capacity files",
    rows: &[],
    show: |ui, shown| shown.views.machine.show(ui, shown.id),
};
