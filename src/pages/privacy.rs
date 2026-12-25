//! What the system remembers.

pub const PAGE: super::Page = super::Page {
    id: "privacy",
    title: "Privacy",
    words: "recent files history forget internet check",
    rows: &[],
    show: |ui, shown| shown.options_page(ui, "This desktop does not have these settings."),
};
