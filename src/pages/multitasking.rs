//! How windows and workspaces behave.

pub const PAGE: super::Page = super::Page {
    id: "multitasking",
    title: "Windows & workspaces",
    words: "title bar buttons snap tiling focus alt tab switcher corners hot effects animations placement",
    rows: &[],
    show: |ui, shown| shown.options_page(ui, "This desktop does not have these settings."),
};
