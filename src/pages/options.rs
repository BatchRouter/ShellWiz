//! Pages, and parts of pages, that are a list of simple choices. Each one is
//! stored as soon as it is made.
#[path = "../linux/pages/options.rs"]
pub(super) mod native;
pub(super) use native::touchscreen;

use super::keep;
use crate::{
    center::{self, Job},
    mark::{self, Place},
};
use eframe::egui::{ComboBox, DragValue, Id, ScrollArea, Sense, TextEdit, Ui, vec2};
use native::{COMMAND, Change, Corner, Font, Gesture, Kind, Number, Page, Row};
use std::collections::{HashMap, HashSet};
use wiz_ui::{Button, CONTROL_HEIGHT, Icon, Slider, fonts, palette, settings::settings_card};

const PICKER: f32 = 208.;

/// Larger text needs a wider field.
fn picker(ui: &Ui) -> f32 {
    PICKER * crate::sizes::text(ui.ctx())
}

#[derive(Default)]
pub struct Options {
    pages: HashMap<&'static str, State>,
    fonts: Fonts,
}

#[derive(Default)]
struct State {
    page: Option<Page>,
    read: Job<Page>,
    store: Job<Result<(), String>>,
    waiting: Vec<Change>,
    error: Option<String>,
    more: HashSet<&'static str>,
    edit: Edit,
    /// The last time the page was drawn, to notice when it opens again.
    drawn: u64,
    undone: u64,
    /// The values are read again, and the old ones shown until then.
    stale: bool,
}

/// The chosen file, or nothing when the person changed their mind.
type Picked = Result<Option<String>, String>;

/// What someone is in the middle of.
#[derive(Default)]
struct Edit {
    /// A slider that is being moved, or a text that is being typed.
    number: Option<(Id, f64)>,
    text: Option<(Id, String)>,
    /// The question that needs a second click.
    asking: Option<&'static str>,
    sound: Option<(Row, Job<Picked>)>,
    act: Job<Result<(), String>>,
    clicks: u32,
}

#[derive(Default)]
struct Fonts {
    names: Vec<String>,
    read: Job<Vec<String>>,
    filter: String,
}

impl Fonts {
    fn names(&mut self, ui: &Ui) -> &[String] {
        if let Some(names) = self.read.finished() {
            self.names = names;
        }
        if self.names.is_empty() && !self.read.busy() {
            self.read.start(ui, native::fonts);
        }
        &self.names
    }
}

/// The choices of a page that this computer has. Takes a moment.
pub fn places(id: &str) -> Vec<Place> {
    if !native::has(id) {
        return Vec::new();
    }
    let page = native::read(id);
    let places = page.cards.iter().flat_map(|shown| {
        let rows = shown.rows.iter().chain(&shown.more);
        rows.map(|row| Place {
            card: shown.card.title,
            title: row.title,
        })
    });
    places.filter(|place| !place.title.is_empty()).collect()
}

impl Options {
    /// Draws the choices of a page. Draws nothing when the desktop has none.
    pub fn show(&mut self, ui: &mut Ui, id: &'static str) {
        if native::has(id) {
            ui.push_id(("options", id), |ui| {
                self.pages
                    .entry(id)
                    .or_default()
                    .show(ui, id, &mut self.fonts);
            });
        }
    }

    /// Something else on the page has changed the values.
    pub fn read_again(&mut self) {
        for state in self.pages.values_mut() {
            state.stale = true;
        }
    }

    /// Like [`Self::show`], and says so when this computer has none of it.
    pub fn page(&mut self, ui: &mut Ui, id: &'static str, nothing: &str) {
        self.show(ui, id);
        let empty = |state: &State| {
            state
                .page
                .as_ref()
                .is_some_and(|page| page.cards.is_empty())
        };
        if self.pages.get(id).is_none_or(empty) {
            center::muted(ui, nothing);
        }
    }
}

impl State {
    fn show(&mut self, ui: &mut Ui, id: &'static str, fonts: &mut Fonts) {
        let pass = ui.ctx().cumulative_pass_nr();
        if pass > self.drawn + 1 {
            // Something else may have changed the values since.
            self.page = self.page.take().filter(|_| self.store.busy());
            self.edit = Edit::default();
            self.error = None;
        }
        self.drawn = pass;
        if std::mem::replace(&mut self.undone, keep::undone()) != keep::undone() {
            self.page = None;
        }
        if let Some(page) = self.read.finished()
            && self.waiting.is_empty()
            && !self.store.busy()
        {
            self.page = Some(page);
        }
        if let Some(result) = self.store.finished() {
            self.error = result.err();
            if self.waiting.is_empty() {
                self.read.start(ui, move || native::read(id));
            }
        }
        if let Some(result) = self.edit.act.finished() {
            self.error = result.err();
        }
        let stale = std::mem::take(&mut self.stale);
        if stale || (self.page.is_none() && !self.read.busy() && !self.store.busy()) {
            self.read.start(ui, move || native::read(id));
        }
        let Some(page) = &mut self.page else {
            center::waiting(ui, "Reading the settings");
            return;
        };
        if let Some(error) = &self.error {
            center::warning(ui, error);
        }
        let before = self.waiting.len();
        for shown in page.cards.clone() {
            let visible = |row: &&Row| page.matters(row);
            if shown.rows.iter().filter(visible).count() == 0 {
                continue;
            }
            let title = shown.card.title;
            let more: Vec<_> = shown.more.iter().filter(visible).copied().collect();
            let rows: Vec<_> = shown.rows.iter().filter(visible).copied().collect();
            let hidden = |place: Place| {
                place.card == title && more.iter().any(|row| row.title == place.title)
            };
            if mark::wanted(ui.ctx()).is_some_and(hidden) {
                self.more.insert(title);
            }
            settings_card(ui, title, None, |ui| {
                if !shown.card.note.is_empty() {
                    center::muted(ui, shown.card.note);
                }
                for row in &rows {
                    self.waiting
                        .extend(self.edit.row(ui, page, (title, row), fonts));
                }
                if more.is_empty() {
                    return;
                }
                let open = self.more.contains(title);
                let pressed = center::more(ui, open, |ui| {
                    for row in &more {
                        self.waiting
                            .extend(self.edit.row(ui, page, (title, row), fonts));
                    }
                });
                if pressed && !self.more.remove(title) {
                    self.more.insert(title);
                }
            });
        }
        if self.waiting.len() != before {
            self.error = None;
        }
        if !self.waiting.is_empty() && !self.store.busy() {
            let changes = std::mem::take(&mut self.waiting);
            self.store.start(ui, move || native::store(changes));
        }
        self.reset(ui, id);
    }

    /// One button for the whole page, at its end.
    fn reset(&mut self, ui: &mut Ui, id: &'static str) {
        let Some(page) = self.page.as_ref().filter(|page| !page.cards.is_empty()) else {
            return;
        };
        let titles: Vec<_> = page.cards.iter().map(|shown| shown.card.title).collect();
        let question = format!("Back to the default: {}.", titles.join(", "));
        let ready = !self.store.busy();
        let button = (Icon::Refresh, "Back to the defaults");
        if self.edit.asked(ui, button, &question, ready) {
            self.store.start(ui, move || native::reset(id));
        }
    }
}

impl Edit {
    /// A button that asks once more. True when the answer is yes.
    fn asked(
        &mut self,
        ui: &mut Ui,
        (icon, label): (Icon, &'static str),
        question: &str,
        ready: bool,
    ) -> bool {
        let asked = self.asking == Some(label);
        center::question(ui, label, asked, |ui| {
            if !asked {
                let button = Button::quiet(icon, label);
                if ui.add_enabled(ready, button).clicked() {
                    self.asking = Some(label);
                }
                return false;
            }
            center::warning(ui, question);
            ui.horizontal(|ui| {
                let yes = ui
                    .add_enabled(ready, Button::primary(Icon::Check, label))
                    .clicked();
                let no = ui.add(Button::quiet(Icon::Close, "Cancel")).clicked();
                if yes || no {
                    self.asking = None;
                }
                yes
            })
            .inner
        })
    }

    fn row(
        &mut self,
        ui: &mut Ui,
        page: &mut Page,
        (card, row): (&str, &Row),
        fonts: &mut Fonts,
    ) -> Vec<Change> {
        let drawn = ui.push_id(row.id(), |ui| match row.kind {
            Kind::Switch => {
                let (old, mut on) = (page.on(row, row.key), page.on(row, row.key));
                center::row(ui, row.title, row.detail, |ui| {
                    center::switch(ui, &mut on, row.title);
                });
                one((on != old).then(|| page.change(row, row.key, &on.to_string())))
            }
            Kind::Number(number) => {
                let Some(value) = page.number(row) else {
                    return Vec::new();
                };
                let chosen = self.number(ui, row, value, number);
                one(chosen.map(|value| page.change(row, row.key, &written(value))))
            }
            Kind::Choice(choices) => {
                let current = page.text(row);
                let chosen = pick(ui, page, row, &current, choices);
                one(chosen.map(|value| page.change(row, row.key, value)))
            }
            Kind::Members(names) => {
                let current = if page.has_all(row, names) {
                    "true"
                } else {
                    "false"
                };
                let choices = &[("false", "No"), ("true", "Yes")];
                let chosen = pick(ui, page, row, current, choices);
                one(chosen.map(|on| page.set_members(row, names, on == "true")))
            }
            Kind::Together(choices) => {
                let current = choices.iter().find(|(_, keys)| page.holds(row, keys));
                let chosen = center::row(ui, row.title, row.detail, |ui| {
                    let mut chosen = None;
                    ComboBox::from_id_salt("value")
                        .width(picker(ui))
                        .selected_text(current.map_or("Something else", |(name, _)| name))
                        .show_ui(ui, |ui| {
                            for (name, keys) in choices {
                                let selected = current.is_some_and(|(now, _)| now == name);
                                if ui.selectable_label(selected, *name).clicked() && !selected {
                                    chosen = Some(*keys);
                                }
                            }
                        });
                    chosen
                });
                chosen
                    .into_iter()
                    .flatten()
                    .filter_map(|(key, value)| page.change(row, key, value))
                    .collect()
            }
            Kind::Time => {
                let now = page.number(row).unwrap_or_default();
                let chosen = time(ui, row, now);
                one(chosen.map(|hours| page.change(row, row.key, &written(hours))))
            }
            Kind::Font => {
                let chosen = font(ui, row, &page.text(row), fonts);
                one(chosen.map(|font| page.change(row, row.key, &font)))
            }
            Kind::Sound(switch) => self.sound(ui, page, row, switch),
            Kind::Corner(index) => self.corner(ui, page, row, index),
            Kind::Gesture => self.gesture(ui, page, row),
            Kind::DoubleClick => {
                self.double_click(ui, row, page.number(row).unwrap_or(400.));
                Vec::new()
            }
            Kind::Button(action) => {
                if action.ask.is_empty() {
                    center::row(ui, row.title, row.detail, |ui| {
                        let button = Button::secondary(Icon::View, action.label);
                        if ui.add_enabled(!self.act.busy(), button).clicked() {
                            self.act.start(ui, action.run);
                        }
                    });
                } else if self.asked(
                    ui,
                    (Icon::Trash, action.label),
                    action.ask,
                    !self.act.busy(),
                ) {
                    self.act.start(ui, action.run);
                }
                Vec::new()
            }
        });
        mark::show(ui, card, row.title, drawn.response.rect);
        drawn.inner
    }

    /// Stores a slider's value when it is let go, not on the way there.
    fn number(&mut self, ui: &mut Ui, row: &Row, stored: f64, number: Number) -> Option<f64> {
        center::row(ui, row.title, row.detail, |ui| {
            let id = ui.id().with("number");
            let now = match self.number {
                Some((moving, value)) if moving == id => value,
                _ => stored * number.factor,
            };
            let mut value = now;
            let slider = Slider::new(
                &mut value,
                number.min * number.factor..=number.max * number.factor,
            )
            .step(number.step * number.factor)
            .width(144.)
            .unit(number.unit);
            let slider = ui.add(slider);
            slider.widget_info(|| eframe::egui::WidgetInfo::slider(true, value, row.title));
            if slider.dragged() || slider.has_focus() && value != now {
                self.number = Some((id, value));
            }
            let moving = self.number.is_some_and(|(moving, _)| moving == id);
            if moving && (slider.dragged() || ui.input(|input| input.pointer.any_down())) {
                return None;
            }
            if moving {
                self.number = None;
            }
            let value = value / number.factor;
            (moving || value * number.factor != now)
                .then_some(value)
                .filter(|value| (value - stored).abs() > number.step / 1000.)
        })
    }

    fn sound(
        &mut self,
        ui: &mut Ui,
        page: &mut Page,
        row: &Row,
        switch: Option<&'static str>,
    ) -> Vec<Change> {
        let file = page.text(row);
        let name = std::path::Path::new(&file)
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "No sound chosen".into());
        let mut changes = Vec::new();
        if let Some((asking, job)) = &mut self.sound
            && asking.id() == row.id()
            && let Some(result) = job.finished()
        {
            self.sound = None;
            if let Ok(Some(path)) = result {
                changes.extend(page.change(row, row.key, &path));
            }
        }
        center::row(ui, row.title, &name, |ui| {
            if let Some(key) = switch {
                let old = page.on(row, key);
                let mut on = old;
                center::switch(ui, &mut on, row.title);
                if on != old {
                    changes.extend(page.change(row, key, &on.to_string()));
                }
            }
            let choose = Button::icon(Icon::Folder, "Choose another sound");
            if ui.add_enabled(self.sound.is_none(), choose).clicked() {
                let mut job = Job::default();
                job.start(ui, native::pick_sound);
                self.sound = Some((*row, job));
            }
            let listen = Button::icon(Icon::Play, "Listen");
            if ui.add_enabled(!self.act.busy(), listen).clicked() {
                self.act.start(ui, move || native::play(&file));
            }
        });
        changes
    }

    fn corner(&mut self, ui: &mut Ui, page: &mut Page, row: &Row, index: usize) -> Vec<Change> {
        let old = page.corner(row, index);
        let mut new = old.clone();
        let known = |action: &str| native::CORNERS.iter().find(|(id, _)| *id == action);
        center::row(ui, row.title, row.detail, |ui| {
            center::switch(ui, &mut new.on, row.title);
            ui.add_enabled_ui(old.on, |ui| {
                ComboBox::from_id_salt("corner")
                    .width(picker(ui))
                    .selected_text(known(&old.action).map_or("Run a command", |(_, name)| name))
                    .show_ui(ui, |ui| {
                        for (id, name) in native::CORNERS {
                            ui.selectable_value(&mut new.action, (*id).to_owned(), *name);
                        }
                        let command = known(&old.action).is_none();
                        if ui.selectable_label(command, "Run a command").clicked() && !command {
                            new.action = String::new();
                        }
                    });
            });
        });
        if old.on {
            center::row(ui, "", "Time in the corner before it starts.", |ui| {
                self.wait(ui, &mut new);
                if known(&old.action).is_none()
                    && let Some(command) = self.typed(ui, &old.action, "Command")
                {
                    new.action = command;
                }
            });
        }
        one((new != old).then(|| page.set_corner(row, index, &new)))
    }

    /// How long the pointer has to stay in the corner.
    fn wait(&mut self, ui: &mut Ui, corner: &mut Corner) {
        let id = ui.id().with("wait");
        let held = self.number.filter(|(moving, _)| *moving == id);
        let mut delay = held.map_or(f64::from(corner.delay), |(_, value)| value);
        let wait = ui.add(
            DragValue::new(&mut delay)
                .range(0. ..=1000.)
                // A longer delay set elsewhere stays until someone changes it.
                .clamp_existing_to_range(false)
                .speed(10.)
                .max_decimals(0)
                .suffix(" ms"),
        );
        let changed = held.is_some() || wait.changed();
        if wait.dragged() {
            if changed {
                self.number = Some((id, delay));
            }
        } else {
            self.number = self.number.filter(|(moving, _)| *moving != id);
            if changed && !wait.has_focus() {
                corner.delay = (delay / 10.).round() as u32 * 10;
            }
        }
    }

    /// A text field that hands its text over when it is left.
    fn typed(&mut self, ui: &mut Ui, stored: &str, hint: &str) -> Option<String> {
        let id = ui.id().with("text");
        let mut text = match &self.text {
            Some((typing, text)) if *typing == id => text.clone(),
            _ => stored.to_owned(),
        };
        let field = wiz_ui::text_edit(ui, &mut text)
            .id(id)
            .hint_text(hint)
            .desired_width(picker(ui))
            .show(ui)
            .response;
        if field.changed() || field.has_focus() {
            self.text = Some((id, text));
            return None;
        }
        self.text.take_if(|(typing, _)| *typing == id)?;
        let text = text.trim();
        (text != stored).then(|| text.to_owned())
    }

    fn gesture(&mut self, ui: &mut Ui, page: &mut Page, row: &Row) -> Vec<Change> {
        let stored = page.text(row);
        let old = Gesture::parse(&stored);
        let mut new = old.clone();
        let name = |action: &str| {
            native::GESTURES
                .iter()
                .find(|(id, _)| *id == action)
                .map_or("Something else", |(_, name)| *name)
        };
        center::row(ui, row.title, row.detail, |ui| {
            ComboBox::from_id_salt("gesture")
                .width(picker(ui))
                .selected_text(name(&old.action))
                .show_ui(ui, |ui| {
                    for (id, name) in native::GESTURES {
                        let selected = *id == old.action;
                        if ui.selectable_label(selected, *name).clicked() && !selected {
                            new = Gesture::new(id);
                        }
                    }
                });
        });
        if old.action == COMMAND {
            center::row(ui, "", "", |ui| {
                if let Some(command) = self.typed(ui, &old.extra, "Command") {
                    new.extra = command;
                }
            });
        }
        let changed = new != old;
        one(changed.then(|| page.change(row, row.key, &new.stored())))
    }

    fn double_click(&mut self, ui: &mut Ui, row: &Row, time: f64) {
        center::row(ui, row.title, row.detail, |ui| {
            let colors = palette(ui.ctx());
            let (area, click) =
                ui.allocate_exact_size(vec2(PICKER, CONTROL_HEIGHT), Sense::click());
            let id = click.id.with("last");
            if click.clicked() {
                let now = ui.input(|input| input.time);
                let last = ui.data_mut(|data| data.get_temp::<f64>(id));
                if last.is_some_and(|last| (now - last) * 1000. <= time) {
                    self.clicks += 1;
                    ui.data_mut(|data| data.remove::<f64>(id));
                } else {
                    ui.data_mut(|data| data.insert_temp(id, now));
                }
            }
            click.widget_info(|| {
                eframe::egui::WidgetInfo::labeled(eframe::egui::WidgetType::Button, true, row.title)
            });
            let on = self.clicks % 2 == 1;
            let fill = if on { colors.accent } else { colors.surface };
            let ink = if on { colors.bg } else { colors.muted };
            ui.painter().rect(
                area,
                8,
                fill,
                eframe::egui::Stroke::new(1.0_f32, colors.line),
                eframe::egui::StrokeKind::Inside,
            );
            ui.painter().text(
                area.center(),
                eframe::egui::Align2::CENTER_CENTER,
                if on {
                    "That was one"
                } else {
                    "Double-click here"
                },
                eframe::egui::FontId::proportional(13.),
                ink,
            );
        });
    }
}

fn one(change: Option<Option<Change>>) -> Vec<Change> {
    change.flatten().into_iter().collect()
}

/// Without the noise of binary fractions.
pub(super) fn written(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

/// A list of names. Returns the value that was chosen just now.
fn pick(
    ui: &mut Ui,
    page: &Page,
    row: &Row,
    current: &str,
    choices: &[(&'static str, &'static str)],
) -> Option<&'static str> {
    let name = choices
        .iter()
        .find(|(value, _)| *value == current)
        .map_or(current, |(_, name)| name);
    if let Some(scene) = row.scene {
        let choices: Vec<_> = choices
            .iter()
            .filter(|(value, _)| page.can(value))
            .copied()
            .collect();
        ui.label(fonts::weight(ui.ctx(), row.title, 600.));
        let mut wanted = current;
        let answer = wiz_ui::pictures(ui, row.title, &mut wanted, &choices, {
            |painter, place, value| scene.paint(painter, place, value)
        });
        let chosen = choices.iter().find(|(value, _)| *value == wanted);
        return chosen.filter(|_| answer.changed()).map(|(value, _)| *value);
    }
    center::row(ui, row.title, row.detail, |ui| {
        let mut chosen = None;
        ComboBox::from_id_salt("value")
            .width(picker(ui))
            .selected_text(name)
            .show_ui(ui, |ui| {
                for (value, name) in choices.iter().filter(|(value, _)| page.can(value)) {
                    let selected = *value == current;
                    if ui.selectable_label(selected, *name).clicked() && !selected {
                        chosen = Some(*value);
                    }
                }
            });
        chosen
    })
}

fn time(ui: &mut Ui, row: &Row, now: f64) -> Option<f64> {
    let name = |hours: f64| {
        let minutes = (hours * 60.).round() as u32 % (24 * 60);
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    };
    center::row(ui, row.title, row.detail, |ui| {
        let mut chosen = None;
        ComboBox::from_id_salt("time")
            .width(96.)
            .selected_text(name(now))
            .show_ui(ui, |ui| {
                for quarter in 0..96 {
                    let hours = f64::from(quarter) / 4.;
                    let selected = (hours - now).abs() < 0.01;
                    let label = ui.selectable_label(selected, name(hours));
                    if selected && ui.memory(|memory| memory.everything_is_visible()) {
                        label.scroll_to_me(None);
                    }
                    if label.clicked() && !selected {
                        chosen = Some(hours);
                    }
                }
            });
        chosen
    })
}

fn font(ui: &mut Ui, row: &Row, stored: &str, fonts: &mut Fonts) -> Option<String> {
    let old = Font::parse(stored);
    let mut new = old.clone();
    center::row(ui, row.title, row.detail, |ui| {
        ui.add(
            DragValue::new(&mut new.size)
                .range(6. ..=48.)
                // Another size set elsewhere stays until someone changes it.
                .clamp_existing_to_range(false)
                .speed(0.1)
                .max_decimals(1),
        )
        .on_hover_text("Size");
        ComboBox::from_id_salt("font")
            .width(picker(ui))
            .selected_text(&old.family)
            .show_ui(ui, |ui| {
                fonts.names(ui);
                ui.add(TextEdit::singleline(&mut fonts.filter).hint_text("Search"));
                let wanted = fonts.filter.to_lowercase();
                ScrollArea::vertical().max_height(260.).show(ui, |ui| {
                    for name in &fonts.names {
                        if !name.to_lowercase().contains(&wanted) {
                            continue;
                        }
                        if ui.selectable_label(*name == old.family, name).clicked() {
                            new.family.clone_from(name);
                        }
                    }
                });
            });
    });
    (new != old).then(|| new.stored())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn showing_a_corner_leaves_its_delay_alone() {
        let context = eframe::egui::Context::default();
        for stored in [5, 1505] {
            let mut corner = Corner {
                delay: stored,
                ..Default::default()
            };
            let _ = context.run_ui(Default::default(), |ui| {
                Edit::default().wait(ui, &mut corner);
            });
            assert_eq!(corner.delay, stored);
        }
    }

    #[test]
    fn numbers_are_written_short() {
        assert_eq!(written(0.1 + 0.2), "0.3");
        assert_eq!(written(2700.), "2700");
        assert_eq!(written(-0.0001), "0");
        assert_eq!(written(1.25), "1.25");
    }
}
