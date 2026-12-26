//! The card for short codes on the Shortcuts page.

use super::{
    fill,
    keeper::{Keeper, Stroke},
    rules,
    store::{Code, Saved},
};
use eframe::egui::{Key, TextEdit, Ui};
use std::time::Instant;
use wiz_ui::settings::settings_card;

/// How much of a text the list shows.
const PREVIEW: usize = 40;

const INTRO: &str = "Type a code in any app and it becomes your text. {date}, {time}, {clipboard} and {cursor} are filled in.";
const PASSWORDS: &str =
    "Some apps do not tell which fields are for passwords, so codes can be replaced in them.";
const ELSEWHERE: &str = "Short codes do not work on this desktop.";

#[derive(Default)]
pub struct Card {
    /// The code being written, and the one it takes the place of.
    draft: Option<(Code, Option<String>)>,
    refused: Option<String>,
    /// What was removed last, and where it was.
    removed: Option<(usize, Code)>,
    trial: String,
    apps: bool,
    app: String,
}

impl Card {
    pub fn show(&mut self, ui: &mut Ui) {
        settings_card(ui, "Short codes", Some(INTRO), |ui| {
            if !super::supported() {
                crate::center::muted(ui, ELSEWHERE);
                return;
            }
            match super::saved() {
                Ok(saved) => self.contents(ui, &saved),
                Err(why) => crate::center::warning(ui, why),
            }
        });
    }

    fn contents(&mut self, ui: &mut Ui, saved: &Saved) {
        crate::center::muted(ui, PASSWORDS);
        if let Some(problem) = super::problem() {
            crate::center::warning(ui, problem);
        }
        if !saved.codes.is_empty() {
            let mut on = saved.on;
            crate::desktop::switch_row(ui, "Replace codes", &mut on);
            if on != saved.on {
                super::change(|saved| saved.on = on);
            }
        }
        for (at, code) in saved.codes.iter().enumerate() {
            self.row(ui, at, code);
        }
        self.undo(ui);
        if self.draft.is_some() {
            self.form(ui, saved);
        } else if ui.button("Add code").clicked() {
            self.draft = Some(Default::default());
        }
        if !saved.codes.is_empty() {
            self.try_it(ui, saved);
        }
        self.apps(ui, saved);
    }

    fn row(&mut self, ui: &mut Ui, at: usize, code: &Code) {
        ui.horizontal(|ui| {
            ui.strong(&code.code);
            ui.weak(preview(&code.text));
        });
        ui.horizontal(|ui| {
            if ui.button("Change").clicked() {
                self.draft = Some((code.clone(), Some(code.code.clone())));
                self.refused = None;
            }
            if ui.button("Remove").clicked() {
                self.removed = Some((at, code.clone()));
                super::change(|saved| saved.codes.retain(|one| one.code != code.code));
            }
        });
        ui.separator();
    }

    fn undo(&mut self, ui: &mut Ui) {
        let Some((at, code)) = &self.removed else {
            return;
        };
        let mut back = false;
        ui.horizontal(|ui| {
            ui.label(format!("Removed {}.", code.code));
            back = ui.button("Undo").clicked();
        });
        if back {
            super::change(|saved| {
                if saved.codes.iter().all(|one| one.code != code.code) {
                    saved
                        .codes
                        .insert((*at).min(saved.codes.len()), code.clone());
                }
            });
            self.removed = None;
        }
    }

    fn form(&mut self, ui: &mut Ui, saved: &Saved) {
        let Some((draft, old)) = &mut self.draft else {
            return;
        };
        let width = ui.available_width().min(420.);
        let label = ui.label("Code");
        wiz_ui::text_edit(ui, &mut draft.code)
            .hint_text("Such as ;mail")
            .desired_width(width)
            .show(ui)
            .response
            .response
            .clone()
            .labelled_by(label.id);
        let label = ui.label("Text");
        TextEdit::multiline(&mut draft.text)
            .desired_width(width)
            .desired_rows(3)
            .show(ui)
            .response
            .response
            .clone()
            .labelled_by(label.id);
        if let Some(why) = &self.refused {
            crate::center::warning(ui, why);
        }
        let (mut save, mut cancel) = (false, ui.input(|input| input.key_pressed(Key::Escape)));
        ui.horizontal(|ui| {
            save = ui.button("Save").clicked();
            cancel |= ui.button("Cancel").clicked();
        });
        if save {
            let others = saved.codes.iter().map(|one| one.code.as_str());
            let others = others.filter(|code| Some(*code) != old.as_deref());
            self.refused = rules::refused(&draft.code, &draft.text, others);
            if self.refused.is_none() {
                let (new, old) = (draft.clone(), old.clone());
                super::change(|saved| put(&mut saved.codes, new, old.as_deref()));
                self.draft = None;
                self.removed = None;
            }
        } else if cancel {
            self.draft = None;
            self.refused = None;
        }
    }

    /// Replaces codes in our own field, where nothing from outside listens.
    fn try_it(&mut self, ui: &mut Ui, saved: &Saved) {
        let label = ui.label("Try it here");
        let mut output = TextEdit::multiline(&mut self.trial)
            .desired_width(ui.available_width().min(420.))
            .desired_rows(2)
            .show(ui);
        let field = output.response.response.clone().labelled_by(label.id);
        let Some(cursor) = output.cursor_range.map(|range| range.primary.index) else {
            return;
        };
        if !field.changed() || !saved.on {
            return;
        }
        if let Some((text, cursor)) = expand(&self.trial, cursor, &saved.codes) {
            self.trial = text;
            let cursor = eframe::egui::text::CCursor::new(cursor);
            let range = eframe::egui::text::CCursorRange::one(cursor);
            output.state.cursor.set_char_range(Some(range));
            output.state.store(ui.ctx(), field.id);
        }
    }

    fn apps(&mut self, ui: &mut Ui, saved: &Saved) {
        ui.add_space(wiz_ui::metrics::SPACE[2]);
        let count = saved.off.len();
        let text = if self.apps {
            "Hide the apps where codes are off".to_owned()
        } else {
            format!("Apps where codes are off ({count})")
        };
        if ui.button(text).clicked() {
            self.apps = !self.apps;
        }
        if !self.apps {
            return;
        }
        ui.horizontal(|ui| {
            let typed = wiz_ui::text_edit(ui, &mut self.app)
                .hint_text("Name of an app, such as firefox")
                .desired_width(260.)
                .show(ui)
                .response
                .response
                .clone();
            let entered = typed.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            let add = ui.button("Add app").clicked() || entered;
            let name = rules::name(&self.app);
            if add && !name.is_empty() {
                super::change(|saved| {
                    if !saved.off.contains(&name) {
                        saved.off.insert(0, name);
                    }
                });
                self.app.clear();
            }
        });
        ui.horizontal_wrapped(|ui| {
            for app in &saved.off {
                if ui
                    .button(format!("{app}  ×"))
                    .on_hover_text("Remove")
                    .clicked()
                {
                    super::change(|saved| saved.off.retain(|one| one != app));
                }
            }
        });
    }
}

/// Puts a code into the list, in the place of the one it replaces.
fn put(codes: &mut Vec<Code>, new: Code, old: Option<&str>) {
    match codes.iter_mut().find(|one| Some(one.code.as_str()) == old) {
        Some(one) => *one = new,
        None => codes.push(new),
    }
}

/// The first line of a text, as far as it fits.
fn preview(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let mut shown: String = line.chars().take(PREVIEW).collect();
    if shown.len() < text.len() {
        shown.push('…');
    }
    shown
}

/// The text and the cursor after the code that ends at the cursor is replaced.
fn expand(text: &str, cursor: usize, codes: &[Code]) -> Option<(String, usize)> {
    let mut keeper = Keeper::new(codes.iter().map(|one| one.code.as_str()));
    let now = Instant::now();
    let mut found = None;
    for letter in text.chars().take(cursor) {
        found = keeper.press(Stroke::Char(letter), now);
    }
    let code = &codes[found?];
    let at = |chars: usize| {
        let place = text.char_indices().nth(chars);
        place.map_or(text.len(), |(at, _)| at)
    };
    let start = cursor - code.code.chars().count();
    let with = fill::With {
        now: super::native::local_now(),
        // The field cannot ask for the clipboard.
        clipboard: "",
    };
    let (filled, back) = fill::fill(&code.text, &with);
    let new = format!("{}{filled}{}", &text[..at(start)], &text[at(cursor)..]);
    Some((new, start + filled.chars().count() - back))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes() -> Vec<Code> {
        vec![Code {
            code: ";hi".into(),
            text: "Hej {cursor}!".into(),
        }]
    }

    #[test]
    fn the_try_field_replaces_the_code_at_the_cursor() {
        assert_eq!(
            expand("å ;hi ö", 5, &codes()),
            Some(("å Hej ! ö".into(), 6))
        );
        assert_eq!(expand("å ;hi ö", 7, &codes()), None);
        assert_eq!(expand("", 0, &codes()), None);
    }

    #[test]
    fn a_changed_code_keeps_its_place() {
        let mut list = codes();
        put(
            &mut list,
            Code {
                code: ";b".into(),
                text: "b".into(),
            },
            None,
        );
        put(
            &mut list,
            Code {
                code: ";a".into(),
                text: "a".into(),
            },
            Some(";hi"),
        );
        let names: Vec<&str> = list.iter().map(|one| one.code.as_str()).collect();
        assert_eq!(names, [";a", ";b"]);
    }

    #[test]
    fn only_the_first_line_is_shown() {
        assert_eq!(preview("one\ntwo"), "one…");
        assert_eq!(preview("short"), "short");
    }
}
