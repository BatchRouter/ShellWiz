//! The card for fingers. Only computers with a touch screen have it, and
//! whoever asks search for one of its rows.
use super::Shown;
use crate::{
    mark,
    model::{Appearance, TouchTargets},
};
use eframe::egui::Ui;
use wiz_ui::settings::settings_card;

pub(super) const ROWS: &[&str] = if cfg!(target_os = "linux") {
    &[
        "Larger targets",
        "Open the keyboard at a touched text field",
        "Keyboard button on the taskbar",
        "Small movable keyboard",
    ]
} else if cfg!(windows) {
    &["Larger targets", "Keyboard button on the taskbar"]
} else {
    &["Larger targets"]
};

/// Search opened the page for this card. It stays while the window is open.
#[derive(Default)]
struct Asked(bool);

fn wanted(screen: bool, asked: bool, row: Option<&str>) -> bool {
    screen || asked || row.is_some_and(|row| ROWS.contains(&row))
}

#[cfg(target_os = "linux")]
fn screen(_: &Ui) -> bool {
    super::super::options::touchscreen()
}

/// Elsewhere it is known from the first touch on.
#[cfg(not(target_os = "linux"))]
fn screen(ui: &Ui) -> bool {
    ui.input(|input| input.has_touch_screen())
}

pub(super) fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    let screen = screen(ui);
    let row = mark::wanted(ui.ctx()).map(|place| place.title);
    let asked = shown.state::<Asked>();
    asked.0 = wanted(screen, asked.0, row);
    if asked.0 {
        card(ui, &mut shown.model.appearance);
    }
}

fn card(ui: &mut Ui, look: &mut Appearance) {
    settings_card(ui, "Touch", None, |ui| {
        crate::center::muted(
            ui,
            "Larger targets give buttons and rows more room. Hold a finger down for the menu of the right mouse button.",
        );
        let choices = ui.horizontal_wrapped(|ui| {
            ui.label("Larger targets");
            for (choice, name) in [
                (TouchTargets::Automatic, "After a touch"),
                (TouchTargets::Always, "Always"),
                (TouchTargets::Never, "Never"),
            ] {
                wiz_ui::radio_value(ui, &mut look.touch, choice, name);
            }
        });
        mark::show(ui, "", "Larger targets", choices.response.rect);
        // Only our own window manager sees where a finger went.
        #[cfg(target_os = "linux")]
        if crate::wm::ours::get().is_some() {
            let name = "Open the keyboard at a touched text field";
            crate::desktop::switch_row(ui, name, &mut look.keys_on_touch);
        }
        #[cfg(any(target_os = "linux", windows))]
        crate::desktop::switch_row(ui, "Keyboard button on the taskbar", &mut look.keys_button);
        #[cfg(target_os = "linux")]
        crate::desktop::switch_row(ui, "Small movable keyboard", &mut look.keys_floating);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::RawInput;

    #[test]
    fn a_touch_screen_or_a_search_shows_the_card() {
        assert!(wanted(true, false, None));
        assert!(wanted(false, false, Some("Larger targets")));
        assert!(wanted(false, true, None));
        assert!(!wanted(false, false, None));
        assert!(!wanted(false, false, Some("Pointer speed")));
    }

    #[test]
    fn drawing_the_card_changes_no_choice() {
        let ctx = eframe::egui::Context::default();
        wiz_ui::configure_product_local(&ctx, wiz_ui::Product::ShellWiz);
        let mut look = Appearance::default();
        let _ = ctx.run_ui(RawInput::default(), |ui| card(ui, &mut look));
        assert_eq!(look, Appearance::default());
    }
}
