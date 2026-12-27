//! Keyboard shortcuts of the desktop.
#[path = "../linux/pages/shortcuts.rs"]
mod native;

use crate::{
    center::{self, Job},
    commands,
};
use eframe::egui::{
    Align2, ComboBox, FontId, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo, WidgetType, pos2,
    vec2,
};
#[cfg(test)]
pub(crate) use native::actions;
use native::{CATEGORIES, Change, Data, Heard, OWN, Place, Recorder, Row};
pub(crate) use native::{load, places};
use std::{sync::Arc, time::Duration};
use wiz_ui::{Button, Icon, palette, settings::settings_card};

const ROW_HEIGHT: f32 = 30.;

#[derive(Default)]
pub struct Shortcuts {
    data: Option<Result<Arc<Data>, String>>,
    load: Job<Result<Data, String>>,
    change: Job<Result<Option<Place>, String>>,
    error: Option<String>,
    search: String,
    open: Option<Place>,
    /// Categories that show their rare actions.
    all: [bool; CATEGORIES.len()],
    recording: Option<(Place, Recorder)>,
    conflict: Option<Conflict>,
    draft: Option<Draft>,
    check: Job<Option<String>>,
    missing: Option<String>,
    confirm_delete: Option<String>,
    confirm_reset: bool,
    last_frame: u64,
}

/// A change that would take keys from other actions, held until confirmed.
struct Conflict {
    at: Place,
    text: String,
    change: Change,
}

/// An own shortcut being written. No id means a new one.
#[derive(Default)]
struct Draft {
    id: Option<String>,
    name: String,
    command: String,
}

impl Shortcuts {
    pub fn show(&mut self, ui: &mut Ui) {
        let frame = ui.ctx().cumulative_frame_nr();
        // The page was away, so settings may have changed elsewhere.
        let back = frame != self.last_frame && frame != self.last_frame + 1;
        if (back || self.data.is_none()) && !self.load.busy() {
            self.recording = None;
            self.conflict = None;
            self.confirm_delete = None;
            self.confirm_reset = false;
            self.error = None;
            self.load.start(ui, native::load);
        }
        self.last_frame = frame;
        if let Some(data) = self.load.finished() {
            self.data = Some(data.map(Arc::new));
        }
        if let Some(result) = self.change.finished() {
            match result {
                Ok(new) => {
                    self.error = None;
                    if let Some(new) = new {
                        self.open = Some(new);
                        self.draft = None;
                    }
                }
                Err(error) => self.error = Some(error),
            }
            self.load.start(ui, native::load);
        }
        if let Some(missing) = self.check.finished() {
            self.missing = missing;
        }

        let data = match &self.data {
            Some(Ok(data)) => Arc::clone(data),
            Some(Err(error)) => return center::caution(ui, error),
            None => return center::waiting(ui, "Reading your shortcuts"),
        };
        self.hear(ui, &data);
        wiz_ui::text_edit(ui, &mut self.search)
            .hint_text("Search shortcuts")
            .desired_width(ui.available_width().min(360.))
            .show(ui);
        if let Some(error) = &self.error {
            center::failed(ui, error);
        }
        if !data.can_record {
            center::muted(
                ui,
                "New keys cannot be recorded in this kind of session. Removing and resetting still work.",
            );
        }
        ui.add_enabled_ui(!self.change.busy(), |ui| {
            let query = self.search.trim().to_owned();
            let mut any = false;
            for category in 0..CATEGORIES.len() {
                any |= self.category(ui, &data, category, &query);
            }
            if !any {
                center::muted(ui, "No shortcut matches.");
            }
            if query.is_empty() {
                self.reset_all(ui, &data);
            }
        });
    }

    fn start(&mut self, ui: &Ui, change: Change) {
        self.conflict = None;
        self.change.start(ui, move || native::apply(change));
    }

    /// Takes the answer of a recording.
    fn hear(&mut self, ui: &Ui, data: &Data) {
        let Some((to, recorder)) = &self.recording else {
            return;
        };
        let Some(heard) = recorder.poll() else {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            return;
        };
        let to = to.clone();
        self.recording = None;
        match heard {
            Heard::Keys(key) => self.offer(ui, data, to, key),
            Heard::Typing => {
                self.error = Some(
                    "That key alone is needed for typing. Hold Ctrl, Alt or Super with it.".into(),
                );
            }
            Heard::Failed(reason) => self.error = Some(reason.into()),
            Heard::Cancelled => {}
        }
    }

    /// Adds a combination, or asks first when another action has it.
    fn offer(&mut self, ui: &Ui, data: &Data, to: Place, key: String) {
        let has = |row: &Row| row.keys.iter().any(|used| native::same(used, &key));
        if data.rows.iter().any(|row| row.place == to && has(row)) {
            return;
        }
        let users = native::users(&data.rows, std::slice::from_ref(&key), &to);
        let take: Vec<_> = users.iter().map(|row| row.place.clone()).collect();
        let change = Change::Add {
            to: to.clone(),
            key: key.clone(),
            take,
        };
        if users.is_empty() {
            self.start(ui, change);
        } else {
            self.conflict = Some(Conflict {
                text: format!("{} is used by {}.", written(&key), names(&users)),
                at: to,
                change,
            });
        }
    }

    /// Whether the category had anything to show.
    fn category(&mut self, ui: &mut Ui, data: &Data, category: usize, query: &str) -> bool {
        let rows: Vec<&Row> = data
            .rows
            .iter()
            .filter(|row| row.category == category)
            .filter(|row| query.is_empty() || native::found(row, query))
            .collect();
        if rows.is_empty() && (category != OWN || !query.is_empty()) {
            return false;
        }
        settings_card(ui, CATEGORIES[category], None, |ui| {
            let everything = !query.is_empty() || self.all[category];
            for row in &rows {
                // A rare action that the person set up is worth seeing.
                let mine = row.changed() && !row.keys.is_empty();
                if everything || row.common || mine || self.open.as_ref() == Some(&row.place) {
                    self.action(ui, data, row);
                }
            }
            if category == OWN {
                self.new_own(ui);
            } else if query.is_empty() && rows.iter().any(|row| !row.common) {
                let label = if self.all[category] {
                    "Show fewer"
                } else {
                    "Show all"
                };
                if ui
                    .add(Button::secondary(Icon::ChevronDown, label))
                    .clicked()
                {
                    self.all[category] = !self.all[category];
                }
            }
        });
        true
    }

    fn action(&mut self, ui: &mut Ui, data: &Data, row: &Row) {
        let open = self.open.as_ref() == Some(&row.place);
        if line(ui, row, open) {
            self.open = (!open).then(|| row.place.clone());
            self.recording = None;
            self.conflict = None;
            self.confirm_delete = None;
            self.draft = None;
            self.error = None;
        }
        if !open {
            return;
        }
        ui.indent(("shortcut", &row.place), |ui| {
            for key in &row.keys {
                ui.horizontal(|ui| {
                    if ui.add(Button::secondary(Icon::Close, "Remove")).clicked() {
                        let change = Change::Remove {
                            from: row.place.clone(),
                            key: key.clone(),
                        };
                        self.start(ui, change);
                    }
                    center::muted(ui, &written(key));
                });
            }
            self.buttons(ui, data, row);
            if let Some(conflict) = &self.conflict
                && conflict.at == row.place
            {
                center::warning(ui, &conflict.text);
                let change = conflict.change.clone();
                ui.horizontal(|ui| {
                    if ui
                        .add(Button::primary(Icon::Check, "Use it here instead"))
                        .clicked()
                    {
                        self.start(ui, change);
                    }
                    if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                        self.conflict = None;
                    }
                });
            }
            if row.own.is_some() {
                self.own(ui, row);
            }
        });
    }

    fn buttons(&mut self, ui: &mut Ui, data: &Data, row: &Row) {
        if self
            .recording
            .as_ref()
            .is_some_and(|(to, _)| *to == row.place)
        {
            ui.horizontal(|ui| {
                center::waiting(ui, "Press the keys. Esc cancels.");
                if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                    self.recording = None;
                }
            });
            return;
        }
        ui.horizontal(|ui| {
            if data.can_record && ui.add(Button::primary(Icon::Plus, "Add")).clicked() {
                self.error = None;
                self.conflict = None;
                self.recording = Some((row.place.clone(), Recorder::start(ui.ctx())));
                ui.ctx().request_repaint();
            }
            if row.changed()
                && ui
                    .add(Button::secondary(Icon::Refresh, "Back to default"))
                    .clicked()
            {
                let users = native::users(&data.rows, &row.default, &row.place);
                let change = Change::Reset {
                    to: row.place.clone(),
                    take: users.iter().map(|row| row.place.clone()).collect(),
                };
                if users.is_empty() {
                    self.start(ui, change);
                } else {
                    self.conflict = Some(Conflict {
                        at: row.place.clone(),
                        text: format!("The default keys are used by {}.", names(&users)),
                        change,
                    });
                }
            }
        });
    }

    /// Name, command and removal of an own shortcut.
    fn own(&mut self, ui: &mut Ui, row: &Row) {
        let Some((id, command)) = &row.own else {
            return;
        };
        if self
            .draft
            .as_ref()
            .is_none_or(|draft| draft.id.as_ref() != Some(id))
        {
            self.draft = Some(Draft {
                id: Some(id.clone()),
                name: row.name.clone(),
                command: command.clone(),
            });
            self.missing = row.broken.clone();
        }
        self.form(ui);
        let asked = self.confirm_delete.as_ref() == Some(id);
        center::question(ui, "remove", asked, |ui| {
            if asked {
                center::warning(
                    ui,
                    &format!("Remove \"{}\", its command and its keys?", row.name),
                );
                ui.horizontal(|ui| {
                    if ui.add(Button::primary(Icon::Trash, "Remove")).clicked() {
                        self.confirm_delete = None;
                        self.open = None;
                        self.draft = None;
                        self.start(ui, Change::Delete(id.clone()));
                    }
                    if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                        self.confirm_delete = None;
                    }
                });
            } else if ui
                .add(Button::secondary(Icon::Trash, "Remove this shortcut"))
                .clicked()
            {
                self.confirm_delete = Some(id.clone());
            }
        });
    }

    fn new_own(&mut self, ui: &mut Ui) {
        if self.draft.as_ref().is_some_and(|draft| draft.id.is_none()) {
            self.form(ui);
        } else if ui
            .add(Button::secondary(Icon::Plus, "Add a shortcut"))
            .clicked()
        {
            self.open = None;
            self.recording = None;
            self.missing = None;
            self.draft = Some(Draft::default());
        }
    }

    fn form(&mut self, ui: &mut Ui) {
        let Some(draft) = &mut self.draft else { return };
        let width = ui.available_width().min(360.);
        if draft.id.is_none() {
            let mut chosen = None;
            ComboBox::from_id_salt("shortcut_action")
                .width(width)
                .selected_text("Choose an action, or write a command")
                .show_ui(ui, |ui| {
                    for command in commands::ALL {
                        if ui.selectable_label(false, command.title).clicked() {
                            chosen = Some(command);
                        }
                    }
                });
            if let Some(command) = chosen {
                draft.name = command.title.to_owned();
                draft.command = native::own_command(command.id);
                self.missing = None;
            }
        }
        wiz_ui::text_edit(ui, &mut draft.name)
            .hint_text("Name")
            .char_limit(100)
            .desired_width(width)
            .show(ui);
        let command = wiz_ui::text_edit(ui, &mut draft.command)
            .hint_text("Command")
            .char_limit(1000)
            .desired_width(width)
            .show(ui);
        if command.response.changed() {
            let command = draft.command.clone();
            self.check
                .start(ui, move || native::program_missing(&command));
        }
        if let Some(program) = &self.missing {
            center::warning(
                ui,
                &format!("No program called \"{program}\" was found. You can still save it."),
            );
        }
        let new = draft.id.is_none();
        let ready = !draft.name.trim().is_empty() && !draft.command.trim().is_empty();
        let save = Change::Save {
            id: draft.id.clone(),
            name: draft.name.trim().to_owned(),
            command: draft.command.trim().to_owned(),
        };
        ui.horizontal(|ui| {
            if ui
                .add_enabled(ready, Button::primary(Icon::Check, "Save"))
                .clicked()
            {
                self.start(ui, save);
            }
            if new && ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                self.draft = None;
            }
        });
    }

    fn reset_all(&mut self, ui: &mut Ui, data: &Data) {
        let changed: Vec<_> = data
            .rows
            .iter()
            .filter(|row| row.changed())
            .map(|row| row.place.clone())
            .collect();
        if changed.is_empty() {
            self.confirm_reset = false;
            return;
        }
        let asked = self.confirm_reset;
        center::question(ui, "reset", asked, |ui| {
            if asked {
                self.ask_reset(ui, changed);
            } else if ui
                .add(Button::secondary(Icon::Refresh, "Put all back to default"))
                .clicked()
            {
                self.confirm_reset = true;
            }
        });
    }

    fn ask_reset(&mut self, ui: &mut Ui, changed: Vec<Place>) {
        let count = changed.len();
        center::warning(
            ui,
            &format!(
                "Your changes to {count} {} will be lost. Own shortcuts stay.",
                if count == 1 { "shortcut" } else { "shortcuts" }
            ),
        );
        ui.horizontal(|ui| {
            if ui
                .add(Button::primary(Icon::Refresh, "Put them back"))
                .clicked()
            {
                self.confirm_reset = false;
                self.start(ui, Change::ResetAll(changed));
            }
            if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                self.confirm_reset = false;
            }
        });
    }
}

/// A combination in one line of text.
fn written(key: &str) -> String {
    native::caps(key).join(" + ")
}

fn names(rows: &[&Row]) -> String {
    let names: Vec<_> = rows.iter().map(|row| format!("\"{}\"", row.name)).collect();
    names.join(" and ")
}

/// One action with its keys as caps at the end. True when clicked.
fn line(ui: &mut Ui, row: &Row, open: bool) -> bool {
    let palette = palette(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    let keys: Vec<_> = row.keys.iter().map(|key| written(key)).collect();
    response.widget_info(|| {
        let label = format!("{}: {}", row.name, keys.join(", "));
        WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), label)
    });
    if !ui.is_rect_visible(rect) {
        return response.clicked();
    }
    let painter = ui.painter_at(rect);
    if open || response.hovered() || response.has_focus() {
        painter.rect_filled(rect, 6, palette.hover);
    }
    let font = FontId::proportional(12.);
    let mut right = rect.right() - 6.;
    let gap = 3.;
    // Drawn from the end, so the first combination stays leftmost.
    for (index, key) in row.keys.iter().enumerate().rev() {
        for cap in native::caps(key).into_iter().rev() {
            let text = painter.layout_no_wrap(cap, font.clone(), palette.text);
            let size = vec2(text.size().x + 12., 20.);
            let cap = Rect::from_min_size(pos2(right - size.x, rect.center().y - 10.), size);
            painter.rect(
                cap,
                4,
                palette.panel,
                Stroke::new(1.0_f32, palette.line),
                StrokeKind::Inside,
            );
            painter.galley(cap.center() - text.size() / 2., text, palette.text);
            right = cap.left() - gap;
        }
        if index > 0 {
            right -= 10.;
        }
    }
    if row.keys.is_empty() {
        painter.text(
            pos2(right, rect.center().y),
            Align2::RIGHT_CENTER,
            "None",
            font,
            palette.muted,
        );
        right -= 36.;
    }
    let name = if row.broken.is_some() {
        format!("{} (program not found)", row.name)
    } else {
        row.name.clone()
    };
    let clip = Rect::from_min_max(rect.min, pos2(right - 8., rect.bottom()));
    painter.with_clip_rect(clip).text(
        pos2(rect.left() + 6., rect.center().y),
        Align2::LEFT_CENTER,
        name,
        FontId::proportional(14.),
        palette.text,
    );
    response.clicked()
}
