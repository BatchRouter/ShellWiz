//! System updates, apps, drivers and firmware.
/// What this system has besides the list, such as drivers or only a history.
#[cfg_attr(not(target_os = "linux"), path = "updates/windows_cards.rs")]
mod cards;
#[cfg_attr(target_os = "linux", path = "../linux/pages/updates.rs")]
#[cfg_attr(windows, path = "../windows/pages/updates.rs")]
mod native;

#[cfg(windows)]
mod ours;

use crate::center;
use eframe::egui::Ui;
use native::{Listing, Place, Restart, State, Update};
use std::time::Duration;
use wiz_ui::{Button, Icon, settings::settings_card};

/// For the page of the sources, where a change needs a new search.
#[cfg(target_os = "linux")]
pub(super) fn search() {
    native::check();
}

pub const PAGE: super::Page = super::Page {
    id: "updates",
    title: "Updates",
    words: "update manager upgrade security software firmware driver manager drivers nvidia version",
    rows: &[],
    show: |ui, shown| shown.state::<Updates>().show(ui),
};

/// A list older than this is read again.
const STALE: Duration = Duration::from_secs(300);
const TICK: Duration = Duration::from_millis(300);
/// More than this is not worth drawing one by one.
const MOST_ROWS: usize = 200;

#[derive(Default)]
pub struct Updates {
    cards: cards::Cards,
}

impl Updates {
    pub fn show(&mut self, ui: &mut Ui) {
        native::load(STALE);
        let state = native::state();
        self.cards.read(ui, &state);
        if !state.activity.free() {
            ui.ctx().request_repaint_after(TICK);
        }
        summary_card(ui, &state);
        self.cards.show(ui, &state);
    }
}

fn summary_card(ui: &mut Ui, state: &State) {
    settings_card(ui, "Updates", None, |ui| {
        let listing = match &state.listing {
            Some(Ok(listing)) => Some(listing),
            Some(Err(error)) => {
                center::caution(ui, error);
                None
            }
            None => {
                center::waiting(ui, "Looking for updates");
                return;
            }
        };
        if let Some(listing) = listing {
            let detail = listing.checked.map_or(String::new(), |age| {
                format!("Last checked {}", ago(age.as_secs()))
            });
            let free = state.activity.free();
            let check = center::row(ui, &headline(listing), &detail, |ui| {
                ui.add_enabled(free, Button::secondary(Icon::Refresh, "Check now"))
                    .clicked()
            });
            if check {
                native::check();
            }
        }
        cards::outcome(ui, state, Place::Updates);
        match state.restart {
            Some(Restart::Computer) => {
                center::caution(ui, "Restart the computer to finish installing.");
            }
            Some(Restart::Session) => {
                center::caution(ui, "Sign out and in again to finish installing.");
            }
            None => {}
        }
        let waiting = listing.is_some_and(|listing| !listing.ready.is_empty());
        cards::install(ui, state, waiting);
    });
}

fn history_card(ui: &mut Ui, history: &[native::Past]) {
    settings_card(ui, "What was installed", None, |ui| {
        for past in history {
            center::row(
                ui,
                &format!("{}: {}", past.when, past.what),
                &past.names,
                |_| {},
            );
        }
    });
}

fn lists(ui: &mut Ui, listing: &Listing) {
    let groups: [(&str, Option<&str>, &[Update]); 3] = [
        ("Available updates", None, &listing.ready),
        (
            "Held back",
            Some("The system keeps these at their current version for now."),
            &listing.held,
        ),
        (
            "Skipped",
            Some("You chose to skip these."),
            &listing.ignored,
        ),
    ];
    for (title, about, updates) in groups {
        if updates.is_empty() {
            continue;
        }
        settings_card(ui, title, about, |ui| {
            for update in updates.iter().take(MOST_ROWS) {
                let detail = if update.security {
                    format!("Security. {}", update.summary)
                } else {
                    update.summary.clone()
                };
                center::row(ui, &update.name, &detail, |ui| {
                    center::muted(ui, &shortened(&update.version));
                });
            }
            if updates.len() > MOST_ROWS {
                center::muted(ui, &format!("And {} more.", updates.len() - MOST_ROWS));
            }
        });
    }
}

#[cfg(target_os = "linux")]
fn how_often(minutes: Option<u32>) -> String {
    match minutes {
        None => "Only when I ask".into(),
        Some(1440) => "Every day".into(),
        Some(10_080) => "Every week".into(),
        Some(minutes) if minutes % 60 == 0 => format!("Every {} hours", minutes / 60),
        Some(minutes) => format!("Every {minutes} minutes"),
    }
}

fn headline(listing: &Listing) -> String {
    let count = listing.ready.len();
    let security = listing.ready.iter().filter(|u| u.security).count();
    let updates = match count {
        0 if listing.held.is_empty() && listing.ignored.is_empty() => {
            return "Everything is up to date".into();
        }
        0 => return "Nothing to install".into(),
        1 => "1 update".into(),
        _ => format!("{count} updates"),
    };
    match security {
        0 => updates,
        _ if security == count => format!("{updates} for security"),
        _ => format!("{updates}, {security} of them for security"),
    }
}

fn ago(seconds: u64) -> String {
    let (value, unit) = match seconds {
        0..60 => return "just now".into(),
        60..3600 => (seconds / 60, "minute"),
        3600..86_400 => (seconds / 3600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    let s = if value == 1 { "" } else { "s" };
    format!("{value} {unit}{s} ago")
}

/// Long version numbers would push the name away.
fn shortened(version: &str) -> String {
    match version.char_indices().nth(24) {
        Some((end, _)) => format!("{}...", &version[..end]),
        None => version.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_headline_counts_updates_and_security() {
        let update = |security| Update {
            id: String::new(),
            name: "a".into(),
            version: "1".into(),
            arch: "amd64".into(),
            summary: String::new(),
            security,
        };
        let mut listing = Listing::default();
        assert_eq!(headline(&listing), "Everything is up to date");
        listing.held.push(update(false));
        assert_eq!(headline(&listing), "Nothing to install");
        listing.ready = vec![update(true), update(false), update(false)];
        assert_eq!(headline(&listing), "3 updates, 1 of them for security");
        listing.ready = vec![update(true)];
        assert_eq!(headline(&listing), "1 update for security");
        assert_eq!(ago(30), "just now");
        assert_eq!(ago(3600), "1 hour ago");
        assert_eq!(ago(200_000), "2 days ago");
    }
}
