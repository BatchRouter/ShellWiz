//! The switch for new versions of this desktop itself.
use crate::center;
use eframe::egui::Ui;
use shellwiz::renew::{self, Record, State};
use std::time::{Duration, Instant};
use wiz_ui::settings::settings_card;

const STALE: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Ours {
    read: Option<Instant>,
    on: bool,
    record: Option<Record>,
    error: Option<String>,
}

impl Ours {
    pub fn show(&mut self, ui: &mut Ui) {
        // A switch that nothing follows would promise too much.
        if !crate::renew::offered() {
            return;
        }
        let Some(folder) = renew::folder() else {
            return;
        };
        if self.read.is_none_or(|read| read.elapsed() > STALE) {
            self.read = Some(Instant::now());
            self.on = renew::wanted(&folder);
            self.record = renew::read(&folder);
        }
        if self.card(ui) {
            self.error = renew::want(&folder, self.on).err();
            self.read = None;
        }
    }

    /// Returns whether the switch was used.
    fn card(&mut self, ui: &mut Ui) -> bool {
        let before = self.on;
        settings_card(ui, "This desktop", None, |ui| {
            let detail = detail(self.on, self.record.as_ref());
            center::row(ui, "Install new versions", &detail, |ui| {
                center::switch(ui, &mut self.on, "Install new versions");
            });
            if let Some(error) = &self.error {
                center::failed(ui, error);
            }
        });
        before != self.on
    }
}

fn detail(on: bool, record: Option<&Record>) -> String {
    match record {
        Some(Record { version, state }) if *state == State::Broken => {
            format!("Version {version} did not work, so the one before is back.")
        }
        _ if !on => "New versions are not fetched.".into(),
        Some(Record { version, state }) if *state == State::Waiting => {
            format!("Version {version} is installed when you sign in again.")
        }
        _ => "They are installed when you sign in.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_says_what_happened_or_comes_next() {
        let noted = |state| {
            Some(Record {
                version: "1.2.3".into(),
                state,
            })
        };
        let says = |on, state| detail(on, noted(state).as_ref());
        assert!(says(true, State::Waiting).contains("sign in again"));
        assert!(says(false, State::Waiting).contains("not fetched"));
        for on in [true, false] {
            assert!(says(on, State::Broken).contains("did not work"));
        }
        assert_eq!(says(true, State::Kept), detail(true, None));
    }
}
