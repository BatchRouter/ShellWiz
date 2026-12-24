//! Text sizes and smoothing.

pub const PAGE: super::Page = super::Page {
    id: "fonts",
    title: "Fonts",
    words: "text size scaling letters smoothing hinting monospace",
    show: |ui, shown| shown.options_page(ui, "This desktop does not have these settings."),
};
