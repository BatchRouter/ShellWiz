//! Fingers on a touchpad or touchscreen.

pub const PAGE: super::Page = super::Page {
    id: "gestures",
    title: "Gestures",
    words: "touchpad touchscreen fingers swipe pinch tap",
    rows: &[],
    show: |ui, shown| shown.options_page(ui, "This computer has no touchpad or touchscreen."),
};
