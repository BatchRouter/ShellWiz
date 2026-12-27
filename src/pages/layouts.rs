//! Keyboard layouts and how to switch between them.
#[path = "../linux/pages/layouts.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::{Align, ComboBox, Ui};
#[cfg(target_os = "linux")]
pub(crate) use native::read;
use native::{Change, Group, Names, Source, Status};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

const READ_INTERVAL: Duration = Duration::from_secs(5);
const MOST_FOUND: usize = 6;
const MOST_SHOWN: usize = 34;

#[derive(Default)]
pub struct Layouts {
    status: Option<Result<Status, String>>,
    read: Job<(Result<Status, String>, Option<Names>)>,
    last_read: Option<Instant>,
    change: Job<Result<(), String>>,
    error: Option<String>,
    names: Names,
    search: String,
    /// The entry waiting for a second click before it is removed.
    removing: Option<Source>,
    /// A new combination was chosen that needs a new sign-in.
    switched: bool,
    /// The rarely used choices are open.
    more: bool,
    /// A change failed, so the reason is scrolled into view.
    reveal: bool,
    /// The group of options whose switches are shown.
    group: Option<String>,
}

impl Layouts {
    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        settings_card(ui, "Keyboard layouts", None, |ui| {
            let status = match &self.status {
                Some(Ok(status)) => status.clone(),
                Some(Err(error)) => return center::caution(ui, error),
                None => return center::waiting(ui, "Reading the keyboard settings"),
            };
            if std::mem::take(&mut self.reveal) {
                ui.scroll_to_cursor(Some(Align::TOP));
            }
            if let Some(error) = &self.error {
                center::failed(ui, error);
            }
            let mut change = None;
            ui.add_enabled_ui(!self.change.busy(), |ui| {
                self.list(ui, &status, &mut change);
                self.add(ui, &status, &mut change);
                if status.sources.len() > 1 {
                    self.switching(ui, &status, &mut change);
                }
                self.rare(ui, &status, &mut change);
            });
            if let Some(change) = change {
                let keys = matches!(change, Change::Switch(_) | Change::Options { .. });
                self.switched |= keys && status.switch_waits;
                self.error = None;
                self.change.start(ui, move || native::change(&change));
            }
        });
    }

    fn update(&mut self, ui: &Ui) {
        if let Some((status, names)) = self.read.finished() {
            self.status = Some(status);
            if let Some(names) = names {
                self.names = names;
            }
        }
        if let Some(result) = self.change.finished() {
            self.switched &= result.is_ok();
            self.reveal = result.is_err();
            self.error = result.err();
            // Show what the desktop kept, not what was asked for.
            self.last_read = None;
        }
        if !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            let names = self.names.layouts.is_empty();
            self.read
                .start(ui, move || (native::read(), names.then(native::names)));
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);
    }

    fn list(&mut self, ui: &mut Ui, status: &Status, change: &mut Option<Change>) {
        if status.sources.is_empty() {
            center::muted(ui, "The system's own layout is in use.");
        }
        let layouts = status.sources.iter().filter(|s| s.kind == "xkb").count();
        let last = status.sources.len().saturating_sub(1);
        for (index, source) in status.sources.iter().enumerate() {
            let name = name_of(&self.names, source);
            ui.push_id(index, |ui| {
                let asked = self.removing.as_ref() == Some(source);
                center::question(ui, "remove", asked, |ui| {
                    if asked {
                        let question = format!("Remove {name}?");
                        let detail = "It leaves this list only. You can add it again.";
                        center::row(ui, &question, detail, |ui| {
                            if ui.add(Button::quiet(Icon::Back, "Cancel")).clicked() {
                                self.removing = None;
                            }
                            if ui.add(Button::primary(Icon::Close, "Remove")).clicked() {
                                self.removing = None;
                                *change = Some(Change::Remove(source.clone()));
                            }
                        });
                        return;
                    }
                    let detail = if source.kind != "xkb" {
                        "Input method"
                    } else if index == 0 && last > 0 {
                        "Used first"
                    } else {
                        ""
                    };
                    center::row(ui, &name, detail, |ui| {
                        let may_remove = source.kind != "xkb" || layouts > 1;
                        if ui
                            .add_enabled(may_remove, Button::icon(Icon::Close, "Remove"))
                            .clicked()
                        {
                            self.removing = Some(source.clone());
                        }
                        for (earlier, allowed, icon, label) in [
                            (false, index < last, Icon::ChevronDown, "Move down"),
                            (true, index > 0, Icon::Up, "Move up"),
                        ] {
                            if ui.add_enabled(allowed, Button::icon(icon, label)).clicked() {
                                *change = Some(Change::Move(source.clone(), earlier));
                            }
                        }
                    });
                });
            });
        }
    }

    fn add(&mut self, ui: &mut Ui, status: &Status, change: &mut Option<Change>) {
        if status.most.is_some_and(|most| status.sources.len() >= most) {
            center::muted(ui, "The list is full. Remove a layout to add another.");
            return;
        }
        wiz_ui::text_edit(ui, &mut self.search)
            .hint_text("Search for a language to add a layout")
            .desired_width(
                ui.available_width()
                    .min(320. * crate::sizes::text(ui.ctx())),
            )
            .show(ui);
        let query = self.search.trim();
        if query.is_empty() {
            return;
        }
        let found = matching(&self.names.layouts, query, &status.sources);
        if found.is_empty() {
            center::muted(ui, "No layout matches.");
        }
        let mut chosen = None;
        for (id, name) in found.iter().take(MOST_FOUND) {
            if center::row(ui, name, "", |ui| {
                ui.add(Button::secondary(Icon::Plus, "Add")).clicked()
            }) {
                chosen = Some(id.clone());
            }
        }
        if found.len() > MOST_FOUND {
            center::muted(ui, "Type more to see fewer layouts.");
        }
        if let Some(id) = chosen {
            self.search.clear();
            *change = Some(Change::Add(Source::layout(&id)));
        }
    }

    fn switching(&mut self, ui: &mut Ui, status: &Status, change: &mut Option<Change>) {
        let shortcuts: Vec<_> = status.shortcuts.iter().filter_map(|s| keys(s)).collect();
        if !shortcuts.is_empty() {
            center::muted(
                ui,
                &format!("Switch layouts with {}.", shortcuts.join(" or ")),
            );
        }
        let current = match status.switches.as_slice() {
            [] => None,
            [first, ..] => Some(first.clone()),
        };
        let name = |switch: &Option<String>| match switch {
            None => "Nothing else".to_owned(),
            Some(switch) => self
                .names
                .switches
                .iter()
                .find(|(code, _)| code == switch)
                .map_or_else(|| switch.clone(), |(_, name)| name.clone()),
        };
        let mut chosen = current.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(if shortcuts.is_empty() {
                "Switch layouts with"
            } else {
                "Also switch with"
            });
            ComboBox::from_id_salt("layout_switch")
                .width(240.)
                .selected_text(name(&chosen))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, None, name(&None));
                    for (code, label) in &self.names.switches {
                        ui.selectable_value(&mut chosen, Some(code.clone()), label);
                    }
                });
        });
        if chosen != current {
            *change = Some(Change::Switch(chosen));
        }
    }
}

/// What a row of a one-choice group shows for no option at all.
const DEFAULT: &str = "Default";

impl Layouts {
    fn rare(&mut self, ui: &mut Ui, status: &Status, change: &mut Option<Change>) {
        if self.switched {
            center::muted(ui, "Sign out and in again for the new keys to work.");
        }
        let pressed = center::more(ui, self.more, |ui| {
            if let Some(per_window) = status.per_window {
                let mut on = per_window;
                crate::desktop::switch_row(ui, "Each window keeps its own layout", &mut on);
                if on != per_window {
                    *change = Some(Change::PerWindow(on));
                }
            }
            if status.preview {
                for source in status.sources.iter().filter(|s| s.kind == "xkb") {
                    let name = name_of(&self.names, source);
                    ui.push_id(&source.id, |ui| {
                        center::row(ui, &name, "", |ui| {
                            if ui
                                .add(Button::secondary(Icon::Search, "Show keys"))
                                .clicked()
                            {
                                self.error = native::show_keys(&source.id).err();
                            }
                        });
                    });
                }
            }
            for group in &self.names.groups {
                ui.push_id(&group.code, |ui| {
                    if group.one_only {
                        one_of(ui, group, &status.options, change);
                    } else {
                        several(ui, group, &status.options, &mut self.group, change);
                    }
                });
            }
        });
        if pressed {
            self.more = !self.more;
            self.group = None;
        }
    }
}

fn one_of(ui: &mut Ui, group: &Group, set: &[String], change: &mut Option<Change>) {
    let current = group.options.iter().find(|(code, _)| set.contains(code));
    let current = current.map(|(code, _)| code.clone());
    let mut chosen = current.clone();
    let shown = |code: &Option<String>| {
        code.as_ref()
            .and_then(|code| group.options.iter().find(|(c, _)| c == code))
            .map_or(DEFAULT, |(_, name)| name)
    };
    // Some names are sentences. The open list has them in full.
    let mut selected = shown(&chosen).to_owned();
    if let Some((end, _)) = selected.char_indices().nth(MOST_SHOWN) {
        selected.truncate(end);
        selected.push_str("...");
    }
    center::row(ui, &group.title, "", |ui| {
        ComboBox::from_id_salt("option")
            .width(280.)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut chosen, None, DEFAULT);
                for (code, name) in &group.options {
                    ui.selectable_value(&mut chosen, Some(code.clone()), name);
                }
            });
    });
    if chosen != current {
        *change = Some(Change::Options {
            drop: group.options.iter().map(|(code, _)| code.clone()).collect(),
            add: chosen.map(|code| (group.code.clone(), code)),
        });
    }
}

fn several(
    ui: &mut Ui,
    group: &Group,
    set: &[String],
    open: &mut Option<String>,
    change: &mut Option<Change>,
) {
    let chosen: Vec<_> = group
        .options
        .iter()
        .filter(|(code, _)| set.contains(code))
        .map(|(_, name)| name.as_str())
        .collect();
    let is_open = open.as_ref() == Some(&group.code);
    center::row(ui, &group.title, &chosen.join(", "), |ui| {
        let label = if is_open { "Done" } else { "Choose" };
        if ui
            .add(Button::secondary(Icon::ChevronDown, label))
            .clicked()
        {
            *open = (!is_open).then(|| group.code.clone());
        }
    });
    if !is_open {
        return;
    }
    for (code, name) in &group.options {
        let was = set.contains(code);
        let mut on = was;
        crate::desktop::switch_row(ui, name, &mut on);
        if on != was {
            *change = Some(Change::Options {
                drop: vec![code.clone()],
                add: on.then(|| (group.code.clone(), code.clone())),
            });
        }
    }
}

/// The plain name, or the raw id of something the keyboard rules do not know.
fn name_of(names: &Names, source: &Source) -> String {
    (source.kind == "xkb")
        .then(|| names.layouts.iter().find(|(id, _)| *id == source.id))
        .flatten()
        .map_or_else(|| source.id.clone(), |(_, name)| name.clone())
}

/// Layouts not in the list yet that have every typed word, the closest first.
fn matching<'a>(
    layouts: &'a [(String, String)],
    query: &str,
    present: &[Source],
) -> Vec<&'a (String, String)> {
    let query = query.to_lowercase();
    let mut found: Vec<_> = layouts
        .iter()
        .filter(|(id, _)| !present.contains(&Source::layout(id)))
        .filter_map(|layout| {
            let name = layout.1.to_lowercase();
            let words = query
                .split_whitespace()
                .all(|word| name.contains(word) || layout.0 == word);
            let later = (!name.starts_with(&query), layout.0.contains('+'));
            words.then_some((later, layout))
        })
        .collect();
    found.sort_by_key(|(later, _)| *later);
    found.into_iter().map(|(_, layout)| layout).collect()
}

/// `<Super>space` as `Super + Space`. Special keys of some keyboards are left out.
fn keys(shortcut: &str) -> Option<String> {
    if shortcut.contains("XF86") {
        return None;
    }
    let mut words = Vec::new();
    let mut rest = shortcut;
    while let Some((modifier, after)) = rest.strip_prefix('<').and_then(|r| r.split_once('>')) {
        words.push(
            if modifier == "Primary" {
                "Ctrl"
            } else {
                modifier
            }
            .to_owned(),
        );
        rest = after;
    }
    let mut key = rest.replace('_', " ");
    if let Some(first) = key.get(..1) {
        let first = first.to_uppercase();
        key.replace_range(..1, &first);
        words.push(key);
    }
    (!words.is_empty()).then(|| words.join(" + "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_search_skips_listed_ones_and_puts_the_plain_layout_first() {
        let layouts = [
            ("se+nodeadkeys", "Swedish (no dead keys)"),
            ("fi+smi", "Northern Saami (Finland, Swedish keys)"),
            ("se", "Swedish"),
            ("us", "English (US)"),
        ]
        .map(|(id, name)| (id.to_owned(), name.to_owned()));
        let ids = |query, present: &[Source]| {
            matching(&layouts, query, present)
                .iter()
                .map(|(id, _)| id.as_str())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids("swedish", &[]), ["se", "se+nodeadkeys", "fi+smi"]);
        assert_eq!(
            ids("swedish", &[Source::layout("se")]),
            ["se+nodeadkeys", "fi+smi"]
        );
        assert_eq!(ids("us", &[]), ["us"]);
        assert!(ids("klingon", &[]).is_empty());
    }

    #[test]
    fn shortcuts_are_shown_as_key_names() {
        assert_eq!(keys("<Super>space").as_deref(), Some("Super + Space"));
        assert_eq!(keys("<Primary><Alt>k").as_deref(), Some("Ctrl + Alt + K"));
        assert_eq!(keys("<Shift>XF86Keyboard"), None);
        assert_eq!(keys(""), None);
    }
}
