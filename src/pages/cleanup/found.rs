//! The look for files, the groups, the question and the move.
use super::{entry, files, list};
use crate::{
    center::{self, Job},
    cleanup::{self, Group, Item, Kind, Places, Running},
    desktop_icons::size_text,
};
use eframe::egui::Ui;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};
use wiz_ui::{Button, Icon};

struct Shelf {
    group: Arc<Group>,
    chosen: bool,
    open: bool,
}

struct Move {
    job: Job<Result<String, String>>,
    stop: Arc<AtomicBool>,
    done: Arc<AtomicUsize>,
    total: usize,
}

#[derive(Default)]
pub struct Found {
    look: Job<Vec<Group>>,
    shelves: Option<Vec<Shelf>>,
    asking: bool,
    moving: Option<Move>,
    result: Option<Result<String, String>>,
}

/// What is ticked.
#[derive(Default, PartialEq, Eq, Debug)]
struct Chosen {
    files: u64,
    bytes: u64,
    /// The part of it that is in the Trash.
    trash: u64,
    trash_bytes: u64,
}

fn chosen<'a>(groups: impl Iterator<Item = &'a Group>) -> Chosen {
    let mut sum = Chosen::default();
    for group in groups {
        let count: u64 = group.items.iter().map(|item| item.files).sum();
        if group.kind == Kind::Trash {
            sum.trash += count;
            sum.trash_bytes += group.size();
        } else {
            sum.files += count;
            sum.bytes += group.size();
        }
    }
    sum
}

fn question(sum: &Chosen) -> Vec<String> {
    let mut lines = Vec::new();
    if sum.files > 0 {
        lines.push(format!(
            "Move {} ({}) out of the way? You can bring them back for 30 days.",
            files(sum.files),
            size_text(sum.bytes)
        ));
    }
    if sum.trash > 0 {
        lines.push(format!(
            "{} ({}) from the Trash will be deleted for good. They cannot be brought back.",
            files(sum.trash),
            size_text(sum.trash_bytes)
        ));
    }
    lines
}

fn outcome(result: &cleanup::store::Cleaned, stopped: bool) -> String {
    let mut text = Vec::new();
    if stopped {
        text.push("Stopped.".to_owned());
    }
    if result.moved > 0 {
        text.push(format!("Moved {}.", files(result.moved)));
    }
    if result.deleted > 0 {
        text.push(format!("Deleted {} from the Trash.", files(result.deleted)));
    }
    if result.stayed > 0 {
        text.push(format!(
            "{} stayed, because they changed or are in use.",
            files(result.stayed)
        ));
    }
    if text.is_empty() {
        text.push("Nothing was moved.".to_owned());
    }
    text.join(" ")
}

/// `today`, `1 day`, `12 days`.
fn age(since: i64, now: i64) -> String {
    match (now - since).max(0) / 86_400 {
        0 => "today".into(),
        1 => "1 day".into(),
        days => format!("{days} days"),
    }
}

impl Found {
    fn look(&mut self, ui: &Ui, places: &Places) {
        let places = places.clone();
        self.shelves = None;
        self.asking = false;
        self.look.start(ui, move || {
            cleanup::scan(&places, cleanup::now(), &Running::now())
        });
    }

    fn clean(&mut self, ui: &Ui, places: &Places) {
        let groups: Vec<_> = self
            .shelves
            .iter()
            .flatten()
            .filter(|shelf| shelf.chosen)
            .map(|shelf| Arc::clone(&shelf.group))
            .collect();
        let stop = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicUsize::new(0));
        let total = groups.iter().map(|group| group.items.len()).sum();
        let mut job = Job::default();
        let (places, stopping, counting) = (places.clone(), stop.clone(), done.clone());
        job.start(ui, move || {
            let items = |trash: bool| -> Vec<&Item> {
                groups
                    .iter()
                    .filter(|group| (group.kind == Kind::Trash) == trash)
                    .flat_map(|group| &group.items)
                    .collect()
            };
            cleanup::clean(
                &places,
                &items(false),
                &items(true),
                cleanup::now(),
                Running::now,
                &stopping,
                &counting,
            )
            .map(|result| outcome(&result, stopping.load(Ordering::Relaxed)))
        });
        self.moving = Some(Move {
            job,
            stop,
            done,
            total,
        });
        self.shelves = None;
        self.asking = false;
    }

    /// Returns true when what was cleaned up has changed.
    pub fn show(&mut self, ui: &mut Ui, places: &Places) -> bool {
        if let Some(groups) = self.look.finished() {
            let shelves = groups.into_iter().map(|group| Shelf {
                // The Trash is deleted for good, so it is ticked by hand.
                chosen: group.kind != Kind::Trash && !group.items.is_empty(),
                open: false,
                group: Arc::new(group),
            });
            self.shelves = Some(shelves.collect());
        }
        if let Some(moving) = &mut self.moving {
            if let Some(result) = moving.job.finished() {
                self.result = Some(result);
                self.moving = None;
                return true;
            }
            let done = moving.done.load(Ordering::Relaxed);
            let part = done as f32 / moving.total.max(1) as f32;
            wiz_ui::progress(ui, "Cleaning up", part);
            if ui.add(Button::secondary(Icon::Close, "Stop")).clicked() {
                moving.stop.store(true, Ordering::Relaxed);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            return false;
        }
        match &self.result {
            Some(Ok(text)) => center::muted(ui, text),
            Some(Err(text)) => center::warning(ui, text),
            None => {}
        }
        if self.look.busy() {
            center::waiting(ui, "Looking for files…");
            return false;
        }
        let mut again = false;
        match &mut self.shelves {
            None => {
                center::muted(
                    ui,
                    "Temporary files that apps make again by themselves. You see each one first.",
                );
                again = ui
                    .add(Button::secondary(Icon::Search, "Look for files"))
                    .clicked();
            }
            Some(shelves) if shelves.is_empty() => {
                center::muted(ui, "There is nothing to clean up.");
                again = ui
                    .add(Button::secondary(Icon::Search, "Look again"))
                    .clicked();
            }
            Some(shelves) => {
                for shelf in shelves.iter_mut() {
                    draw(ui, shelf, &mut self.asking);
                }
                let sum = chosen(
                    shelves
                        .iter()
                        .filter(|shelf| shelf.chosen)
                        .map(|shelf| &*shelf.group),
                );
                let any = sum.files + sum.trash > 0;
                self.asking &= any;
                let mut confirmed = false;
                ui.add_space(8.);
                center::question(ui, "clean up", self.asking, |ui| {
                    if self.asking {
                        for line in question(&sum) {
                            ui.label(line);
                        }
                        ui.horizontal(|ui| {
                            let verb = format!("Clean up {}", files(sum.files + sum.trash));
                            confirmed = ui.add(Button::primary(Icon::Trash, &verb)).clicked();
                            if ui.add(Button::secondary(Icon::Back, "Keep them")).clicked() {
                                self.asking = false;
                            }
                        });
                    } else {
                        ui.horizontal(|ui| {
                            let button = Button::primary(Icon::Trash, "Clean up");
                            if ui.add_enabled(any, button).clicked() {
                                self.asking = true;
                            }
                            again = ui.add(Button::quiet(Icon::Refresh, "Look again")).clicked();
                        });
                    }
                });
                if confirmed {
                    self.clean(ui, places);
                }
            }
        }
        if again {
            self.result = None;
            self.look(ui, places);
        }
        false
    }
}

fn draw(ui: &mut Ui, shelf: &mut Shelf, asking: &mut bool) {
    let group = &shelf.group;
    let title = group.kind.title();
    let close = group
        .close
        .iter()
        .map(|app| format!("Close {app} first."))
        .collect::<Vec<_>>()
        .join(" ");
    let count: u64 = group.items.iter().map(|item| item.files).sum();
    let mut detail = if count == 0 {
        String::new()
    } else {
        format!("{} · {}", files(count), size_text(group.size()))
    };
    if !close.is_empty() {
        detail = format!("{close} {detail}").trim().to_owned();
    }
    center::row(ui, &title, &detail, |ui| {
        if group.items.is_empty() {
            return;
        }
        let mut chosen = shelf.chosen;
        if wiz_ui::checkbox(ui, &mut chosen, "Include").changed() {
            // The question named other numbers.
            *asking = false;
        }
        shelf.chosen = chosen;
        let (icon, label) = if shelf.open {
            (Icon::ChevronDown, "Hide files")
        } else {
            (Icon::ChevronRight, "Show files")
        };
        if ui.add(Button::quiet(icon, label)).clicked() {
            shelf.open = !shelf.open;
        }
    });
    if shelf.open {
        let now = cleanup::now();
        list(ui, ("found", &title), group.items.len(), |ui, at| {
            let item = &group.items[at];
            let end = format!("{}  ·  {}", size_text(item.size), age(item.since, now));
            entry(ui, &item.shown, &end, |_| {});
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cleanup::store::Cleaned;

    #[test]
    fn the_question_says_what_goes_for_good() {
        let mut sum = Chosen {
            files: 2,
            bytes: 2_000,
            ..Chosen::default()
        };
        assert_eq!(question(&sum).len(), 1);
        sum.trash = 1;
        sum.trash_bytes = 5;
        let lines = question(&sum);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].contains("1 file (5 bytes)") && lines[1].contains("for good"));
    }

    #[test]
    fn the_outcome_is_plain() {
        let result = Cleaned {
            moved: 3,
            deleted: 0,
            stayed: 1,
        };
        assert_eq!(
            outcome(&result, false),
            "Moved 3 files. 1 file stayed, because they changed or are in use."
        );
        assert_eq!(outcome(&Cleaned::default(), true), "Stopped.");
        assert_eq!(age(0, 86_399), "today");
        assert_eq!(age(0, 3 * 86_400), "3 days");
    }
}
