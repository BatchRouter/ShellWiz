//! Layouts, key repeat and the text cursor.
use super::Shown;
use eframe::egui::Ui;

pub const PAGE: super::Page = super::Page {
    id: "keyboard",
    title: "Keyboard",
    words: "typing layout language input key repeat delay speed caret cursor blink emoji symbols",
    rows: if cfg!(target_os = "linux") {
        &["Each window keeps its own layout", "Emoji and symbols"]
    } else {
        &[]
    },
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    #[cfg(target_os = "linux")]
    {
        shown.state::<super::layouts::Layouts>().show(ui);
        shown.options(ui);
        emoji(ui);
    }
    #[cfg(not(target_os = "linux"))]
    shown.system(ui, crate::system_controls::Section::Keyboard);
}

#[cfg(target_os = "linux")]
fn emoji(ui: &mut Ui) {
    wiz_ui::settings::settings_card(ui, "Emoji and symbols", None, |ui| {
        ui.label("The Super key and the period key open them in our own session. Elsewhere, search for \"emoji\".");
        let clear = wiz_ui::Button::secondary(wiz_ui::Icon::Trash, "Clear used last");
        if ui.add(clear).clicked() {
            crate::emoji::clear_used();
        }
    });
}
