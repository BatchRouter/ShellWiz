//! Windows installs its updates in its own page, so this one has a button for
//! it and the history.
use super::{
    history_card, lists,
    native::{self, Activity, Past, Place, State},
};
use crate::center::{self, Job};
use eframe::egui::Ui;
use wiz_ui::{Button, Icon};

#[derive(Default)]
pub struct Cards {
    /// The finished work the history belongs to.
    seen: Option<u32>,
    reading: Job<Vec<Past>>,
    history: Vec<Past>,
    more: bool,
    ours: super::ours::Ours,
}

impl Cards {
    pub(super) fn read(&mut self, ui: &Ui, state: &State) {
        if let Some(history) = self.reading.finished() {
            self.history = history;
        }
        if state.activity.free() && self.seen != Some(state.finished) {
            self.seen = Some(state.finished);
            self.reading.start(ui, native::history);
        }
    }

    pub(super) fn show(&mut self, ui: &mut Ui, state: &State) {
        self.ours.show(ui);
        if let Some(Ok(listing)) = &state.listing {
            lists(ui, listing);
        }
        if self.history.is_empty() {
            return;
        }
        if center::more(ui, self.more, |ui| history_card(ui, &self.history)) {
            self.more = !self.more;
        }
    }
}

pub(super) fn install(ui: &mut Ui, _: &State, waiting: bool) {
    if waiting {
        center::muted(ui, "Install them in the update settings.");
    }
    let button = Button::secondary(Icon::Open, "Open update settings");
    if ui.add(button).clicked() {
        native::open_update_page();
    }
}

pub(super) fn outcome(ui: &mut Ui, state: &State, _: Place) {
    if state.activity == Activity::Checking {
        center::waiting(ui, "Checking for updates");
    }
    if let Some(failure) = &state.failure {
        center::failed(ui, failure);
    }
    if let Some(done) = state.done {
        center::muted(ui, done);
    }
}
