//! What the computer starts, and how long it waits for another choice.
#[path = "../linux/pages/boot.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::Ui;
use native::{Choice, Entry, Kind, Saved, Start, Status};
use wiz_ui::{Button, Dropdown, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "boot",
    title: "Computer start",
    words: "boot grub menu dual systems windows kernel older version default restart into",
    rows: &[
        "Start with",
        "Show the list of systems",
        "Time to choose",
        "The next start only",
    ],
    show: |ui, shown| shown.state::<Page>().show(ui),
};

pub fn present() -> bool {
    static FOUND: super::hardware::presence::Presence = super::hardware::presence::Presence::new();
    FOUND.get(native::present)
}

const PICKER: f32 = 260.;
const WAITS: [u32; 5] = [3, 5, 10, 30, 60];
const PASSWORD: &str = "Waiting for the system. It may ask for your password.";

#[derive(Default)]
pub struct Page {
    status: Option<Result<Status, String>>,
    read: Job<Result<Status, String>>,
    entries: Vec<Entry>,
    list: Job<Result<Vec<Entry>, String>>,
    /// What is chosen but not saved.
    choice: Option<Choice>,
    save: Job<Result<Saved, String>>,
    saved: bool,
    /// The systems that saving would drop from the list.
    lost: Vec<String>,
    /// The entry in the box for the next start.
    once: String,
    note: Job<Result<(), String>>,
    error: Option<String>,
    /// The last time the page was drawn, to notice when it opens again.
    drawn: u64,
}

/// What a person did on the page.
enum Act {
    List,
    Save { fewer: bool },
    Undo,
    Once(Option<String>),
}

impl Page {
    fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let status = match &self.status {
            None => return center::waiting(ui, "Reading how the computer starts"),
            Some(Err(error)) => return center::caution(ui, error),
            Some(Ok(status)) => status.clone(),
        };
        let mut choice = self.choice.clone().unwrap_or(status.choice.clone());
        let busy = self.save.busy() || self.list.busy() || self.note.busy();
        let mut act = None;
        settings_card(ui, "Every start", None, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                self.every_start(ui, &status, &mut choice, &mut act);
            });
            self.saving(ui, choice != status.choice, &mut act);
        });
        if status.remembers && !status.own_files {
            settings_card(ui, "The next start only", None, |ui| {
                ui.add_enabled_ui(!busy, |ui| self.next_start(ui, &status, &mut act));
            });
        }
        self.choice = (choice != status.choice).then_some(choice);
        if let Some(act) = act {
            self.act(ui, &status, act);
        }
    }

    fn update(&mut self, ui: &Ui) {
        let pass = ui.ctx().cumulative_pass_nr();
        let reopened = pass > self.drawn + 1;
        self.drawn = pass;
        if let Some(status) = self.read.finished() {
            self.status = Some(status);
        }
        let mut again = reopened;
        if let Some(result) = self.save.finished() {
            again = true;
            match result {
                Ok(Saved::Done) => {
                    self.choice = None;
                    self.saved = true;
                }
                Ok(Saved::Lost(lost)) => self.lost = lost,
                Err(error) => self.error = Some(error),
            }
        }
        if let Some(result) = self.note.finished() {
            again = true;
            self.error = result.err();
        }
        match self.list.finished() {
            Some(Ok(entries)) => self.entries = entries,
            Some(Err(error)) => self.error = Some(error),
            None => {}
        }
        if reopened {
            self.saved = false;
            self.error = None;
        }
        if again && !self.save.busy() && !self.note.busy() {
            self.read.start(ui, native::read);
        }
    }

    fn act(&mut self, ui: &Ui, status: &Status, act: Act) {
        self.error = None;
        self.saved = false;
        self.lost.clear();
        match act {
            Act::List => self.list.start(ui, native::list),
            Act::Undo => self.choice = None,
            Act::Once(id) => self.note.start(ui, move || native::once(id.as_deref())),
            Act::Save { fewer } => {
                if fewer {
                    // What was read before still names them.
                    self.entries.clear();
                }
                let (status, choice) = (status.clone(), self.choice.clone());
                if let Some(choice) = choice {
                    self.save
                        .start(ui, move || native::save(&status, &choice, fewer));
                }
            }
        }
    }

    fn every_start(
        &self,
        ui: &mut Ui,
        status: &Status,
        choice: &mut Choice,
        act: &mut Option<Act>,
    ) {
        if !status.own_files {
            let detail = match (&choice.start, self.entries.first()) {
                (Start::First, Some(first)) => format!("Now {}", first.title),
                (Start::First, None) => "New versions of this system come first".into(),
                (Start::Last, _) => "Stays until you choose another one in the list".into(),
                (Start::Other(_), _) => "Without it, the first one starts".into(),
            };
            center::row(ui, "Start with", &detail, |ui| {
                let mut start = Some(choice.start.clone());
                let names = starts(status, choice, &self.entries);
                let mut options: Vec<_> = names
                    .iter()
                    .map(|(start, name)| (Some(start.clone()), name.as_str()))
                    .collect();
                if self.entries.is_empty() {
                    options.push((None, "Another system…"));
                }
                ui.add(Dropdown::new("Start with", &mut start, &options).width(PICKER));
                match start {
                    Some(start) => choice.start = start,
                    None => *act = Some(Act::List),
                }
            });
            if !status.remembers {
                center::muted(
                    ui,
                    "This computer starts from a drive that cannot keep the last choice.",
                );
            }
        }
        let detail = if choice.shown {
            "Each time, before a system starts"
        } else {
            "Hold Shift or press Esc right after turning the computer on to see it"
        };
        center::row(ui, "Show the list of systems", detail, |ui| {
            let mut shown = choice.shown;
            center::switch(ui, &mut shown, "Show the list of systems");
            if shown != choice.shown {
                choice.shown = shown;
                choice.wait = match (shown, status.choice.shown) {
                    (now, before) if now == before => status.choice.wait,
                    (true, _) => Some(5),
                    (false, _) => Some(0),
                };
            }
        });
        if choice.shown {
            center::row(ui, "Time to choose", "", |ui| {
                let names = waits(choice.wait);
                let options: Vec<_> = names
                    .iter()
                    .map(|(wait, name)| (*wait, name.as_str()))
                    .collect();
                ui.add(Dropdown::new("Time to choose", &mut choice.wait, &options).width(PICKER));
            });
        }
    }

    /// The buttons and sentences below the choices.
    fn saving(&self, ui: &mut Ui, changed: bool, act: &mut Option<Act>) {
        if let Some(error) = &self.error {
            center::failed(ui, error);
        }
        if self.save.busy() {
            center::waiting(
                ui,
                "Making the new list and checking it. This takes a moment.",
            );
        } else if self.list.busy() || self.note.busy() {
            center::waiting(ui, PASSWORD);
        } else if !self.lost.is_empty() {
            let sentence = format!(
                "Not saved yet. These would no longer be in the list: {}. Connect their drive first, or save without them.",
                self.lost.join(", ")
            );
            center::warning(ui, &sentence);
            ui.horizontal(|ui| {
                if ui.add(Button::quiet(Icon::Back, "Undo changes")).clicked() {
                    *act = Some(Act::Undo);
                }
                if ui
                    .add(Button::secondary(Icon::Check, "Save without them"))
                    .clicked()
                {
                    *act = Some(Act::Save { fewer: true });
                }
            });
        } else if changed {
            ui.horizontal(|ui| {
                if ui.add(Button::primary(Icon::Check, "Save")).clicked() {
                    *act = Some(Act::Save { fewer: false });
                }
                if ui.add(Button::quiet(Icon::Back, "Undo changes")).clicked() {
                    *act = Some(Act::Undo);
                }
                center::muted(ui, "Not saved yet");
            });
        } else if self.saved {
            center::muted(ui, "Saved.");
        }
    }

    fn next_start(&mut self, ui: &mut Ui, status: &Status, act: &mut Option<Act>) {
        if let Some(next) = &status.next {
            let name = title(&self.entries, next).unwrap_or("Another system");
            center::row(ui, name, "Starts the next time, and only then", |ui| {
                if ui.add(Button::secondary(Icon::Back, "Cancel")).clicked() {
                    *act = Some(Act::Once(None));
                }
            });
        } else if self.entries.is_empty() {
            let detail = "Such as Windows, an older version or a memory test";
            center::row(ui, "Start something else once", detail, |ui| {
                if ui.add(Button::secondary(Icon::List, "Choose")).clicked() {
                    *act = Some(Act::List);
                }
            });
        } else {
            if title(&self.entries, &self.once).is_none() {
                // The first one starts anyway.
                let mut others = self.entries.iter().skip(1);
                let other = others.find(|entry| entry.kind == Kind::System);
                let other = other.or(self.entries.get(1)).unwrap_or(&self.entries[0]);
                self.once.clone_from(&other.id);
            }
            let options: Vec<_> = self
                .entries
                .iter()
                .map(|entry| (entry.id.clone(), entry.title.as_str()))
                .collect();
            let detail = "After that, the usual one starts again";
            center::row(ui, "Start something else once", detail, |ui| {
                if ui.add(Button::secondary(Icon::Check, "Use")).clicked() {
                    *act = Some(Act::Once(Some(self.once.clone())));
                }
                ui.add(
                    Dropdown::new("The next start only", &mut self.once, &options).width(PICKER),
                );
            });
        }
    }
}

fn title<'a>(entries: &'a [Entry], id: &str) -> Option<&'a str> {
    let entry = entries.iter().find(|entry| entry.id == id)?;
    Some(&entry.title)
}

/// What can start every time. A memory test or the recovery mode is not
/// offered, because the computer would never get to the desktop.
fn starts(status: &Status, choice: &Choice, entries: &[Entry]) -> Vec<(Start, String)> {
    let mut found = vec![(Start::First, "The first in the list".to_owned())];
    if status.remembers || status.choice.start == Start::Last {
        found.push((Start::Last, "The one chosen last".into()));
    }
    for kind in [Kind::System, Kind::Older] {
        let entries = entries.iter().filter(|entry| entry.kind == kind);
        found.extend(entries.map(|entry| (Start::Other(entry.id.clone()), entry.title.clone())));
    }
    for start in [&status.choice.start, &choice.start] {
        if let Start::Other(id) = start
            && !found.iter().any(|(known, _)| known == start)
        {
            let name = match id.parse::<u32>() {
                Ok(place) => format!("Number {} in the list", place.saturating_add(1)),
                Err(_) if id.contains('>') => "A certain version".into(),
                Err(_) => "Another system".into(),
            };
            found.push((start.clone(), name));
        }
    }
    found
}

fn waits(now: Option<u32>) -> Vec<(Option<u32>, String)> {
    let mut seconds = WAITS.to_vec();
    if let Some(now) = now
        && !seconds.contains(&now)
    {
        seconds.push(now);
        seconds.sort_unstable();
    }
    let name = |seconds| match seconds {
        1 => "1 second".to_owned(),
        60 => "1 minute".into(),
        _ => format!("{seconds} seconds"),
    };
    let mut found: Vec<_> = seconds
        .into_iter()
        .map(|seconds| (Some(seconds), name(seconds)))
        .collect();
    found.push((None, "Until I choose".into()));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_that_is_set_is_always_offered() {
        let names = |now| waits(now).into_iter().map(|(_, name)| name);
        assert_eq!(names(Some(5)).count(), WAITS.len() + 1);
        assert_eq!(names(Some(7)).nth(2).as_deref(), Some("7 seconds"));
        assert_eq!(names(None).next_back().as_deref(), Some("Until I choose"));
    }
}
