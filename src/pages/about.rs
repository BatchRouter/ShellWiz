//! What this computer is made of.

pub const PAGE: super::Page = super::Page {
    id: "about",
    title: "About this PC",
    words: "system processor cpu memory ram version build hardware specifications",
    rows: &[],
    show: |ui, shown| shown.views.machine.show(ui, shown.id),
};
