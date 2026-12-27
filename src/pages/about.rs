//! What this computer is made of.

pub const PAGE: super::Page = super::Page {
    id: "about",
    title: "About this PC",
    words: "system processor cpu memory ram version build hardware specifications",
    rows: &[],
    show: |ui, shown| {
        let guide = wiz_ui::Button::secondary(wiz_ui::Icon::Info, "Welcome guide");
        if ui.add(guide).clicked() {
            shown.go = Some("welcome");
        }
        shown.views.machine.show(ui, shown.id);
    },
};
