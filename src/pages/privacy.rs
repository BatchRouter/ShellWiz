//! What the system remembers.

pub const PAGE: super::Page = super::Page {
    id: "privacy",
    title: "Privacy",
    words: "recent files history forget internet check search learn chosen",
    rows: &[
        "Learn from what I choose",
        "Left-out folders",
        "Kept at the top",
    ],
    show,
};

const LEARN: &str = "Learn from what I choose";

#[cfg(target_os = "linux")]
fn show(ui: &mut eframe::egui::Ui, shown: &mut super::Shown<'_>) {
    learning(ui, shown);
    super::taskbar::rules::cards(ui);
    shown.options_page(ui, "This desktop does not have more of these settings.");
}

#[cfg(target_os = "linux")]
#[derive(Default)]
struct Forgetting {
    job: crate::center::Job<Result<(), String>>,
    said: Option<Result<(), String>>,
}

#[cfg(target_os = "linux")]
fn learning(ui: &mut eframe::egui::Ui, shown: &mut super::Shown<'_>) {
    use crate::{center, desktop::switch_row};
    use wiz_ui::{Button, Icon, settings::settings_card};

    let before = shown.model.appearance.learn_from_use;
    let mut on = before;
    let state = shown.state::<Forgetting>();
    if let Some(result) = state.job.finished() {
        state.said = Some(result);
    }
    let mut forget = false;
    settings_card(ui, "Search", None, |ui| {
        switch_row(ui, LEARN, &mut on);
        center::muted(
            ui,
            "What you choose most for a word comes first. This stays on this computer.",
        );
        match &state.said {
            Some(Ok(())) => center::muted(ui, "Forgotten."),
            Some(Err(error)) => center::warning(ui, error),
            None => {}
        }
        forget = ui
            .add(Button::secondary(Icon::Trash, "Forget what I chose"))
            .clicked();
    });
    // Switched off, the file goes too.
    if (forget || (before && !on)) && !state.job.busy() {
        state.job.start(ui, crate::learned::forget);
    }
    shown.model.appearance.learn_from_use = on;
}

#[cfg(not(target_os = "linux"))]
fn show(_: &mut eframe::egui::Ui, _: &mut super::Shown<'_>) {}
