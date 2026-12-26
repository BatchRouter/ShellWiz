//! What the system remembers.

pub const PAGE: super::Page = super::Page {
    id: "privacy",
    title: "Privacy",
    words: "recent files history forget internet check search learn chosen weather place clipboard copied paste",
    rows: &[
        "Learn from what I choose",
        "Get the weather",
        "Left-out folders",
        "Kept at the top",
        CLIPS,
    ],
    show,
};

const LEARN: &str = "Learn from what I choose";
const WEATHER: &str = "Get the weather";
const CLIPS: &str = "Clipboard history";

fn clipboard(ui: &mut eframe::egui::Ui, shown: &mut super::Shown<'_>) {
    wiz_ui::settings::settings_card(ui, "Clipboard", None, |ui| {
        let on = &mut shown.model.appearance.clipboard_history;
        crate::desktop::switch_row(ui, CLIPS, on);
        crate::center::muted(
            ui,
            "Keeps the last 50 texts and pictures you copy, for 24 hours, in memory only. \
             Pinned ones are saved in your settings folder until you remove them. \
             Passwords that are marked as secret and copied files are left out.",
        );
    });
}

#[cfg(target_os = "linux")]
fn show(ui: &mut eframe::egui::Ui, shown: &mut super::Shown<'_>) {
    learning(ui, shown);
    weather(ui, shown);
    clipboard(ui, shown);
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

#[cfg(target_os = "linux")]
#[derive(Default)]
struct Weather {
    read: crate::center::Job<(bool, Option<String>)>,
    on: bool,
    looked: Option<std::time::Instant>,
    error: Option<String>,
}

/// The switch of the weather widget, which is off until the person has said
/// yes, there or here.
#[cfg(target_os = "linux")]
fn weather(ui: &mut eframe::egui::Ui, shown: &mut super::Shown<'_>) {
    use crate::{center, desktop::switch_row, widgets::weather};
    use wiz_ui::settings::settings_card;

    let state = shown.state::<Weather>();
    if let Some((on, error)) = state.read.finished() {
        state.on = on;
        state.error = error;
    }
    // The widget on the desktop asks the same question.
    let stale = state
        .looked
        .is_none_or(|looked| looked.elapsed().as_secs() >= 2);
    if stale && !state.read.busy() && !cfg!(test) {
        state.looked = Some(std::time::Instant::now());
        state.read.start(ui, || (weather::allowed(), None));
    }
    let mut on = state.on;
    settings_card(ui, "Weather", None, |ui| {
        switch_row(ui, WEATHER, &mut on);
        center::muted(
            ui,
            "The place you choose is sent to met.no, the Norwegian weather service, about once an hour. Off, nothing is sent, and the place and what was fetched are removed.",
        );
        if let Some(error) = &state.error {
            center::warning(ui, error);
        }
    });
    if on != state.on && !state.read.busy() {
        state.on = on;
        state.looked = Some(std::time::Instant::now());
        state.read.start(ui, move || {
            let error = weather::allow(on).err();
            (weather::allowed(), error)
        });
    }
}

#[cfg(not(target_os = "linux"))]
fn show(ui: &mut eframe::egui::Ui, shown: &mut super::Shown<'_>) {
    // Nothing listens on macOS yet.
    if cfg!(windows) {
        clipboard(ui, shown);
    }
}
