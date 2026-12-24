//! Overview of the computer, with a way to every page.

pub const PAGE: super::Page = super::Page {
    id: "home",
    title: "Home",
    words: "overview general",
    rows: &[],
    show: |ui, shown| shown.go = crate::machine::home(ui),
};
