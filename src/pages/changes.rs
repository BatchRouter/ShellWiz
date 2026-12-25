//! What differs from the defaults, and saving all settings to a file.
mod file;
#[path = "../linux/pages/changes.rs"]
mod native;
mod ours;
#[cfg(test)]
mod tests;
mod values;

use super::Shown;
use crate::{
    center::{self, Job},
    desktop::switch_row,
    mark::{self, Place},
    model::{DEFAULT_BAR_PINS, Model},
};
use eframe::egui::Ui;
use file::{Here, Pins, Plan};
use native::{Table, Write};
use ours::Values;
use std::sync::Arc;
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "changes",
    title: "What I changed",
    words: "changed reset defaults set back save export load import file another computer backup undo",
    rows: &[],
    show: |ui, shown| {
        let mut page = std::mem::take(shown.state::<Page>());
        page.show(ui, shown);
        *shown.state::<Page>() = page;
    },
};

#[derive(Clone)]
struct Found {
    tables: Arc<Vec<Table>>,
    /// Options of ours that this computer does not have.
    hidden: Vec<&'static str>,
    zones: Arc<Vec<String>>,
    /// Whether the last load can be taken back.
    kept: bool,
}

#[derive(Default)]
struct Page {
    found: Option<Found>,
    read: Job<Found>,
    /// Writing to the system or to a file, with what to say after it.
    work: Job<Result<&'static str, String>>,
    /// The text of a chosen file.
    open: Job<Result<Option<String>, String>>,
    plan: Option<Plan>,
    /// Whether the plan takes the last load back.
    undoing: bool,
    /// The chosen text, and whether it is the one that undoes.
    chosen: Option<(String, bool)>,
    /// What to apply once the present values are kept.
    keeping: Job<Result<(), String>>,
    applying: Option<Plan>,
    pins: bool,
    all: bool,
    said: Option<&'static str>,
    error: Option<String>,
    drawn: u64,
}

fn find() -> Found {
    let mut hidden = Vec::new();
    if crate::desktop::own_session() || !crate::desktop::can_replace() {
        hidden.push("own_desktop");
    }
    if !crate::session::own() || crate::wm::ours::get().is_none() {
        hidden.extend(["own_lock", "lock_song", "lock_notes"]);
    }
    if crate::control::battery().is_none() {
        hidden.push("battery_text");
    }
    if crate::surfaces::meters::has_graphics() == Some(false) {
        hidden.push("meter_graphics");
    }
    let zones = crate::zones::places();
    Found {
        tables: Arc::new(native::read()),
        hidden,
        zones: Arc::new(zones.into_iter().map(|(_, zone)| zone).collect()),
        kept: native::kept().is_some(),
    }
}

fn page_title(id: &str) -> &'static str {
    let page = super::ALL.iter().find(|page| page.id == id);
    page.map_or("Settings", |page| page.title)
}

fn pins(model: &Model) -> Pins {
    let view = model.view();
    let bar: Vec<_> = match view.taskbar_pins {
        Some(bar) => bar.to_vec(),
        // Until somebody changes it, the bar shows the first pins of Start.
        None => view
            .pins
            .iter()
            .filter(|pin| file::name_of(pin).is_some())
            .take(DEFAULT_BAR_PINS)
            .cloned()
            .collect(),
    };
    Pins::of(view.pins, &bar)
}

/// Changes our options and tells the system what follows from them.
fn put(shown: &mut Shown<'_>, ours: Values) {
    let twelve = ours.look.clock_12h;
    let follow = shown.model.appearance.clock_12h != twelve;
    ours.put(shown.model);
    if follow {
        shown
            .state::<super::date_time::DateTime>()
            .use_12_hours(twelve);
    }
}

fn pin(model: &mut Model, pin: &Pins, unpin: &Pins) {
    let apps = model.apps.clone();
    let app = |id: &str| {
        apps.iter()
            .find(|app| file::name_of(app).as_deref() == Some(id))
            .cloned()
    };
    // The taskbar first, while Start still decides what it shows by itself.
    for id in pin.taskbar.iter().chain(&unpin.taskbar) {
        if let Some(app) = app(id) {
            model.pin_taskbar(app);
        }
    }
    for id in pin.start.iter().chain(&unpin.start) {
        if let Some(app) = app(id) {
            model.pin(app);
        }
    }
}

/// One option that is not as it came.
struct Changed {
    page: &'static str,
    place: Place,
    name: &'static str,
    now: String,
    first: String,
    back: Back,
}

#[derive(Clone)]
enum Back {
    System(usize, crate::pages::options::native::Row),
    Own(&'static str, serde_json::Value),
}

fn changed(found: &Found, ours: &Values, file_search: bool) -> Vec<Changed> {
    let own = ours.changed().into_iter().filter_map(|(own, now, first)| {
        let hidden =
            found.hidden.contains(&own.field) || own.field == ours::FILE_RESULTS && !file_search;
        (!hidden).then(|| Changed {
            page: own.page,
            place: Place {
                card: "",
                title: own.place,
            },
            name: own.title,
            now: own.words(&now),
            first: own.words(&first),
            back: Back::Own(own.field, first),
        })
    });
    own.chain(system_changes(&found.tables)).collect()
}

fn system_changes(tables: &[Table]) -> impl Iterator<Item = Changed> {
    file::rows(tables)
        .into_iter()
        .filter_map(|(at, card, row)| {
            let table = &tables[at];
            let now = values::value(&table.now, &row)?;
            let first = values::value(&table.first, &row)?;
            (!values::same(&now, &first)).then(|| Changed {
                page: table.page,
                place: Place {
                    card,
                    title: row.title,
                },
                name: row.title,
                now: values::words(&row, &now),
                first: values::words(&row, &first),
                back: Back::System(at, row),
            })
        })
}

/// What setting these back writes to the system, and our options after it.
fn set_back(tables: &[Table], ours: &mut Values, wanted: &[Back]) -> Vec<Write> {
    let mut pages: Vec<_> = tables.iter().map(|table| table.now.clone()).collect();
    let mut writes = Vec::new();
    for back in wanted {
        match back {
            Back::System(at, row) => {
                writes.extend(values::back(&mut pages[*at], &tables[*at].first, row));
            }
            Back::Own(field, first) => {
                ours.set(field, first, &[]);
            }
        }
    }
    writes
}

impl Page {
    fn busy(&self) -> bool {
        self.work.busy() || self.keeping.busy() || self.open.busy() || self.read.busy()
    }

    fn show(&mut self, ui: &mut Ui, shown: &mut Shown<'_>) {
        self.update(ui, shown);
        if let Some(error) = &self.error {
            center::warning(ui, error);
        }
        let Some(found) = self.found.clone() else {
            return center::waiting(ui, "Reading the settings");
        };
        if self.plan.is_some() {
            return self.question(ui);
        }
        self.file_card(ui, shown, &found);
        self.changed_card(ui, shown, &found);
    }

    fn update(&mut self, ui: &Ui, shown: &mut Shown<'_>) {
        let pass = ui.ctx().cumulative_pass_nr();
        if pass > self.drawn + 1 && !self.work.busy() && !self.keeping.busy() {
            // Other pages may have changed values since.
            self.found = None;
            (self.plan, self.chosen, self.said, self.error) = (None, None, None, None);
            self.all = false;
        }
        self.drawn = pass;
        if let Some(found) = self.read.finished() {
            self.found = Some(found);
        }
        if let Some(result) = self.open.finished() {
            match result {
                Ok(text) => self.chosen = text.map(|text| (text, false)),
                Err(error) => self.error = Some(error),
            }
        }
        if let Some((text, undo)) = self.chosen.take() {
            match self.planned(shown.model, &text, undo) {
                Some(Ok(plan)) => (self.plan, self.undoing) = (Some(plan), undo),
                Some(Err(error)) => self.error = Some(error),
                None => self.chosen = Some((text, undo)),
            }
        }
        if let Some(result) = self.keeping.finished()
            && let Some(plan) = self.applying.take()
        {
            match result {
                Ok(()) => self.apply(ui, shown, plan),
                Err(error) => self.error = Some(error),
            }
        }
        if let Some(result) = self.work.finished() {
            match result {
                Ok(said) => self.said = Some(said).filter(|said| !said.is_empty()),
                Err(error) => self.error = Some(error),
            }
            self.read.start(ui, find);
        }
        if self.found.is_none() && !self.read.busy() {
            self.read.start(ui, find);
        }
    }

    fn planned(&self, model: &Model, text: &str, undo: bool) -> Option<Result<Plan, String>> {
        let found = self.found.as_ref()?;
        let apps: Vec<_> = model
            .apps
            .iter()
            .filter_map(|app| Some((file::name_of(app)?, app.label.clone())))
            .collect();
        let here = Here {
            ours: &Values::of(model),
            tables: &found.tables,
            pins: &pins(model),
            apps: &apps,
            zones: &found.zones,
            hidden: &found.hidden,
            page_title,
        };
        Some(file::plan(text, &here, undo))
    }

    fn apply(&mut self, ui: &Ui, shown: &mut Shown<'_>, plan: Plan) {
        put(shown, plan.ours);
        pin(shown.model, &plan.pin, &plan.unpin);
        let (writes, undo) = (plan.writes, self.undoing);
        self.work.start(ui, move || {
            native::store(writes).map(|()| {
                // Kept until it worked, so that it can be tried again.
                if undo {
                    native::forget_kept();
                }
                "The settings were changed."
            })
        });
    }

    /// What a chosen file would change, before anything does.
    fn question(&mut self, ui: &mut Ui) {
        let Some(plan) = &self.plan else { return };
        let undo = self.undoing;
        let mut answer = None;
        settings_card(ui, "What will change", None, |ui| {
            if plan.empty() {
                center::muted(ui, "Nothing would change.");
            }
            ui.horizontal(|ui| {
                if !plan.empty() {
                    let yes = Button::primary(Icon::Check, "Change these");
                    if ui.add_enabled(!self.keeping.busy(), yes).clicked() {
                        answer = Some(true);
                    }
                }
                if ui.add(Button::quiet(Icon::Close, "Cancel")).clicked() {
                    answer = Some(false);
                }
            });
            for line in &plan.lines {
                let detail = format!("Now {}, then {}", line.now, line.then);
                center::row(ui, &line.name, &detail, |_| {});
            }
            if !plan.skipped.is_empty() {
                center::warning(ui, "Left as they are:");
                for skipped in &plan.skipped {
                    ui.label(skipped);
                }
            }
        });
        match answer {
            Some(true) => {
                if let Some(plan) = self.plan.take() {
                    let before = plan.before.clone();
                    // Undoing does not keep itself, so it cannot be undone.
                    self.keeping.start(ui, move || match undo {
                        true => Ok(()),
                        false => native::keep(&before),
                    });
                    self.applying = Some(plan);
                }
            }
            Some(false) => self.plan = None,
            None => {}
        }
    }

    fn file_card(&mut self, ui: &mut Ui, shown: &mut Shown<'_>, found: &Found) {
        let hint = "Passwords, networks and your own files are left out.";
        settings_card(ui, "Save and load", Some(hint), |ui| {
            switch_row(ui, "Save the pinned apps too", &mut self.pins);
            let ready = !self.busy();
            ui.horizontal(|ui| {
                let save = Button::secondary(Icon::Document, "Save to a file");
                if ui.add_enabled(ready, save).clicked() {
                    let pins = self.pins.then(|| pins(shown.model));
                    let ours = Values::of(shown.model);
                    let tables = found.tables.clone();
                    (self.said, self.error) = (None, None);
                    self.work.start(ui, move || {
                        let text = file::compose(&ours, &tables, pins.as_ref());
                        native::save_as(&text).map(|saved| match saved {
                            true => "The settings were saved.",
                            false => "",
                        })
                    });
                }
                let load = Button::secondary(Icon::Folder, "Load from a file");
                if ui.add_enabled(ready, load).clicked() {
                    (self.said, self.error) = (None, None);
                    self.open.start(ui, native::open);
                }
                let undo = Button::quiet(Icon::Back, "Undo the last load");
                if found.kept && ui.add_enabled(ready, undo).clicked() {
                    (self.said, self.error) = (None, None);
                    self.chosen = native::kept().map(|text| (text, true));
                    ui.ctx().request_repaint();
                }
            });
            if let Some(said) = self.said {
                center::muted(ui, said);
            }
        });
    }

    fn changed_card(&mut self, ui: &mut Ui, shown: &mut Shown<'_>, found: &Found) {
        let ours = Values::of(shown.model);
        let list = changed(found, &ours, shown.model.file_search);
        let mut wanted = Vec::new();
        settings_card(ui, "Changed from the default", None, |ui| {
            if list.is_empty() {
                center::muted(ui, "Everything is as it came.");
                return;
            }
            let ready = !self.busy();
            let asked = self.all;
            center::question(ui, "all back", asked, |ui| {
                if asked {
                    center::warning(ui, &format!("Set back {} settings?", list.len()));
                    ui.horizontal(|ui| {
                        let yes = Button::primary(Icon::Check, "Set all back");
                        if ui.add_enabled(ready, yes).clicked() {
                            wanted.extend(list.iter().map(|one| one.back.clone()));
                            self.all = false;
                        }
                        if ui.add(Button::quiet(Icon::Close, "Cancel")).clicked() {
                            self.all = false;
                        }
                    });
                } else {
                    let all = Button::quiet(Icon::Refresh, "Set all back");
                    self.all = ui.add_enabled(ready, all).clicked();
                }
            });
            for (at, one) in list.iter().enumerate() {
                ui.push_id(at, |ui| {
                    let detail = format!(
                        "{} · now {}, default {}",
                        page_title(one.page),
                        one.now,
                        one.first
                    );
                    center::row(ui, one.name, &detail, |ui| {
                        let back = Button::secondary(Icon::Refresh, "Set back");
                        if ui.add_enabled(ready, back).clicked() {
                            wanted.push(one.back.clone());
                        }
                        if ui.add(Button::quiet(Icon::View, "Show")).clicked() {
                            mark::set(ui.ctx(), one.place);
                            shown.go = Some(one.page);
                        }
                    });
                });
            }
        });
        if !wanted.is_empty() {
            let mut after = ours;
            let writes = set_back(&found.tables, &mut after, &wanted);
            put(shown, after);
            (self.said, self.error) = (None, None);
            if !writes.is_empty() {
                self.work
                    .start(ui, move || native::store(writes).map(|()| ""));
            }
        }
    }
}
