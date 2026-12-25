//! Where apps and updates come from.
#[path = "../linux/pages/sources.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::Ui;
use native::{Add, Plan, Setup, Source};
use std::path::PathBuf;
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "sources",
    title: "App sources",
    words: "software sources repository mirror server ppa key download faster source code",
    rows: &["Source code", "Test packages", "Add a source"],
    show: |ui, shown| {
        if shown.state::<Page>().show(ui) {
            shown.go = Some("updates");
        }
    },
};

pub fn present() -> bool {
    static FOUND: super::hardware::presence::Presence = super::hardware::presence::Presence::new();
    FOUND.get(native::present)
}

const WORKING: &str = "Checking the change. The system may ask for your password.";

type Speeds = Result<Vec<(String, f64)>, String>;

#[derive(Default)]
pub struct Page {
    setup: Option<Result<Setup, String>>,
    read: Job<Result<Setup, String>>,
    change: Job<Result<(), String>>,
    /// The line or address being typed.
    typed: String,
    /// The line has no key, and none was chosen yet.
    needs_key: bool,
    choose: Job<Result<Option<PathBuf>, String>>,
    key: Option<PathBuf>,
    /// The row that asks whether it shall be removed.
    removing: Option<(String, Vec<usize>)>,
    measure: Job<Speeds>,
    /// The family that was measured, by name.
    measured: Option<&'static str>,
    speeds: Option<Speeds>,
    error: Option<String>,
    /// The last change was from the add box, so it answers there.
    adding: bool,
    changed: bool,
    drawn: u64,
}

/// What a person did on the page.
enum Act {
    Save(Plan),
    Add,
    Undo,
    Measure(native::Family),
    ChooseKey,
    Updates,
}

impl Page {
    /// Returns whether the person wants to go to the updates.
    fn show(&mut self, ui: &mut Ui) -> bool {
        self.update(ui);
        let setup = match &self.setup {
            None => {
                center::waiting(ui, "Reading the sources");
                return false;
            }
            Some(Err(error)) => {
                center::warning(ui, error);
                return false;
            }
            Some(Ok(setup)) => setup.clone(),
        };
        let mut act = None;
        self.status(ui, &setup, &mut act);
        ui.add_enabled_ui(!self.change.busy(), |ui| {
            self.system_card(ui, &setup, &mut act);
            self.other_card(ui, &setup, &mut act);
            self.add_card(ui, &mut act);
        });
        let go = matches!(act, Some(Act::Updates));
        if let Some(act) = act {
            self.act(ui, &setup, act);
        }
        go
    }

    fn update(&mut self, ui: &Ui) {
        let pass = ui.ctx().cumulative_pass_nr();
        let reopened = pass > self.drawn + 1;
        self.drawn = pass;
        if let Some(setup) = self.read.finished() {
            self.setup = Some(setup);
        }
        let mut again = reopened;
        if reopened {
            self.error = None;
        }
        if let Some(result) = self.change.finished() {
            again = true;
            match result {
                Ok(()) => {
                    self.changed = true;
                    self.typed.clear();
                    self.key = None;
                    self.needs_key = false;
                    self.speeds = None;
                }
                Err(error) => self.error = Some(error),
            }
        }
        match self.choose.finished() {
            Some(Ok(Some(key))) => self.key = Some(key),
            Some(Err(error)) => self.error = Some(error),
            Some(Ok(None)) | None => {}
        }
        if let Some(speeds) = self.measure.finished() {
            self.speeds = Some(speeds);
        }
        if again && !self.change.busy() {
            self.read.start(ui, native::read);
        }
    }

    fn start(&mut self, ui: &Ui, work: impl FnOnce() -> Result<(), String> + Send + 'static) {
        self.changed = false;
        self.change.start(ui, work);
    }

    fn act(&mut self, ui: &Ui, setup: &Setup, act: Act) {
        self.error = None;
        self.adding = matches!(act, Act::Add | Act::ChooseKey);
        match act {
            Act::Save(plan) => self.start(ui, move || native::save(&plan)),
            Act::Undo => self.start(ui, native::undo),
            Act::Add => match native::add(setup, &self.typed, self.key.as_deref()) {
                Ok(Add::Plan(plan)) => self.start(ui, move || native::save(&plan)),
                Ok(Add::Ppa(name)) => self.start(ui, move || native::add_ppa(&name)),
                Ok(Add::NeedsKey) => self.needs_key = true,
                Err(error) => self.error = Some(error),
            },
            Act::Measure(family) => {
                self.measured = Some(family.name);
                self.speeds = None;
                self.measure.start(ui, move || native::fastest(&family));
            }
            Act::ChooseKey => self.choose.start(ui, || {
                crate::control::pick_file("Choose a key", "Keys", &["*.asc", "*.gpg", "*.key"])
            }),
            Act::Updates => self.changed = false,
        }
    }

    /// What just happened, and the way back.
    fn status(&self, ui: &mut Ui, setup: &Setup, act: &mut Option<Act>) {
        if self.change.busy() {
            center::waiting(ui, WORKING);
            return;
        }
        if let Some(error) = self.error.as_ref().filter(|_| !self.adding) {
            center::warning(ui, error);
        }
        if self.changed {
            center::muted(
                ui,
                "Changed. New apps show after the next search for updates.",
            );
        }
        if !self.changed && !setup.undo {
            return;
        }
        ui.horizontal(|ui| {
            if self.changed
                && ui
                    .add(Button::secondary(Icon::Open, "Go to updates"))
                    .clicked()
            {
                *act = Some(Act::Updates);
            }
            if setup.undo
                && ui
                    .add(Button::quiet(Icon::Back, "Undo the last change"))
                    .clicked()
            {
                *act = Some(Act::Undo);
            }
        });
    }

    fn system_card(&mut self, ui: &mut Ui, setup: &Setup, act: &mut Option<Act>) {
        settings_card(ui, "The system", None, |ui| {
            let own = setup.sources.iter().filter(|source| source.system);
            if own.clone().next().is_none() {
                center::muted(ui, "No sources of the system are set up.");
            }
            for source in own {
                self.source(ui, setup, source, act);
            }
            if let Some(mut on) = setup.source_code {
                let detail = "Only needed to change and build programs";
                center::row(ui, "Source code", detail, |ui| {
                    let before = on;
                    center::switch(ui, &mut on, "Source code");
                    if on != before {
                        *act = Some(Act::Save(native::set_source_code(setup, on)));
                    }
                });
            }
            if let Some(mut on) = setup.test_packages {
                let detail = "Newer and less tried. Most people leave this off";
                center::row(ui, "Test packages", detail, |ui| {
                    let before = on;
                    center::switch(ui, &mut on, "Test packages");
                    if on != before {
                        *act = Some(Act::Save(native::set_test_packages(setup, on)));
                    }
                });
            }
            for family in &setup.families {
                self.server(ui, setup, family, act);
            }
        });
    }

    fn server(&self, ui: &mut Ui, setup: &Setup, family: &native::Family, act: &mut Option<Act>) {
        let name = format!("Faster server for {}", family.name);
        let detail = format!("Now {}", family.current);
        center::row(ui, &name, &detail, |ui| {
            ui.add_enabled_ui(!self.measure.busy(), |ui| {
                ui.push_id(family.name, |ui| {
                    if ui
                        .add(Button::secondary(Icon::Search, "Find the fastest"))
                        .clicked()
                    {
                        *act = Some(Act::Measure(family.clone()));
                    }
                });
            });
        });
        if self.measured != Some(family.name) {
            return;
        }
        if self.measure.busy() {
            center::waiting(ui, "Measuring servers. This takes a few seconds.");
        }
        match &self.speeds {
            Some(Err(error)) => center::warning(ui, error),
            Some(Ok(speeds)) => {
                for (url, speed) in speeds {
                    let now = *url == family.current;
                    let mut detail = native::readable(*speed);
                    if now {
                        detail.push_str(", in use");
                    }
                    ui.push_id(url, |ui| {
                        center::row(ui, url, &detail, |ui| {
                            if !now && ui.add(Button::secondary(Icon::Check, "Use")).clicked() {
                                *act = Some(Act::Save(native::set_server(setup, family, url)));
                            }
                        });
                    });
                }
            }
            None => {}
        }
    }

    fn source(&mut self, ui: &mut Ui, setup: &Setup, source: &Source, act: &mut Option<Act>) {
        let key = (source.file.clone(), source.ids.clone());
        let detail = format!("{}  ·  {}", source.address, source.key.words());
        ui.push_id(&key, |ui| {
            center::row(ui, &source.name, &detail, |ui| {
                let mut on = source.on;
                center::switch(ui, &mut on, &source.name);
                if on != source.on {
                    *act = Some(Act::Save(native::switch(setup, source, on)));
                }
                if !source.system && ui.add(Button::secondary(Icon::Trash, "Remove")).clicked() {
                    self.removing = Some(key.clone());
                }
            });
        });
        let asked = self.removing.as_ref() == Some(&key);
        center::question(ui, ("remove", &key), asked, |ui| {
            if !asked {
                return;
            }
            center::warning(
                ui,
                &format!(
                    "Remove {}? Apps from it stay, but get no more updates.",
                    source.name
                ),
            );
            ui.horizontal(|ui| {
                if ui.add(Button::primary(Icon::Trash, "Remove it")).clicked() {
                    self.removing = None;
                    *act = Some(Act::Save(native::remove(setup, source)));
                }
                if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                    self.removing = None;
                }
            });
        });
    }

    fn other_card(&mut self, ui: &mut Ui, setup: &Setup, act: &mut Option<Act>) {
        settings_card(ui, "Other sources", None, |ui| {
            let others = setup.sources.iter().filter(|source| !source.system);
            if others.clone().next().is_none() {
                center::muted(ui, "No other sources are set up.");
            }
            for source in others {
                self.source(ui, setup, source, act);
            }
        });
    }

    fn add_card(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        settings_card(ui, "Add a source", None, |ui| {
            center::muted(ui, "Paste the line or address that its makers give.");
            ui.horizontal(|ui| {
                let field = wiz_ui::text_edit(ui, &mut self.typed)
                    .hint_text("deb https://… or ppa:owner/name")
                    .desired_width((ui.available_width() - 120.).max(200.))
                    .show(ui);
                if field.response.changed() {
                    self.needs_key = false;
                    self.key = None;
                    self.error = None;
                }
                let filled = !self.typed.trim().is_empty();
                ui.add_enabled_ui(filled, |ui| {
                    if ui.add(Button::primary(Icon::Create, "Add")).clicked() {
                        *act = Some(Act::Add);
                    }
                });
            });
            if self.adding && self.change.busy() {
                center::waiting(ui, WORKING);
            }
            if let Some(error) = self.error.as_ref().filter(|_| self.adding) {
                center::warning(ui, error);
            }
            if !self.needs_key {
                return;
            }
            let chosen = self.key.as_ref().and_then(|key| key.file_name());
            match chosen {
                Some(name) => {
                    let text = format!("Key: {}. Press Add.", name.to_string_lossy());
                    center::muted(ui, &text);
                }
                None => center::warning(
                    ui,
                    "A key is needed for this source. Its makers give it as a file.",
                ),
            }
            if ui
                .add(Button::secondary(Icon::Open, "Choose a key file"))
                .clicked()
            {
                *act = Some(Act::ChooseKey);
            }
        });
    }
}
