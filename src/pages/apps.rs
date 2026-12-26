//! Default apps, startup apps, connected devices and installed apps.
#[path = "../linux/pages/apps.rs"]
mod native;

use crate::{
    center::{self, Job},
    desktop::switch_row,
    packages::{Change, ChangeKind},
};
use eframe::egui::{
    Align, ColorImage, ComboBox, Id, Image, Sense, TextureHandle, TextureOptions, Ui,
    load::SizedTexture, vec2,
};
use native::{Action, App, Media, Plan, Role, Source, Startup};
pub(crate) use native::{can_remove, start_usual};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "apps",
    title: "Apps",
    words: "default browser mail video music photos startup autostart sign-in installed programs uninstall remove",
    rows: &[],
    show: |ui, shown| shown.state::<Apps>().show(ui),
};

/// Away from the page for longer than this, and everything is read again.
const AWAY: Duration = Duration::from_secs(3);
const ICON: f32 = 24.;
/// More than this appears only when asked for.
const FIRST: usize = 12;
const DELAYS: [u32; 6] = [0, 5, 10, 20, 30, 60];
/// The cards above can still fill in this time.
const SETTLING: Duration = Duration::from_millis(700);

struct Installed {
    app: native::Installed,
    icon: Option<TextureHandle>,
}

/// What the person is asked before an app goes.
struct Removal {
    path: PathBuf,
    source: Source,
    /// Only packages have one, once the system has answered.
    plan: Option<Plan>,
}

#[derive(Default)]
pub struct Apps {
    seen: Option<Instant>,
    roles: Job<Vec<Role>>,
    role_list: Option<Vec<Role>>,
    /// Whether other apps show our open and save window.
    window: Job<bool>,
    window_on: Option<bool>,
    startup: Job<Vec<Startup>>,
    startup_list: Option<Vec<Startup>>,
    media: Job<Option<Media>>,
    media_now: Option<Media>,
    installed: Job<Vec<native::Installed>>,
    installed_list: Option<Vec<Installed>>,

    /// Every quick change, and the card that shows why it failed.
    change: Job<Result<(), String>>,
    place: Place,
    error: Option<String>,

    adding: Option<Adding>,
    dropping: Option<String>,
    more_media: bool,

    search: String,
    all: bool,
    removal: Option<Removal>,
    /// An app that search asked to remove.
    asked: Option<PathBuf>,
    /// Since when its question is kept in sight.
    followed: Option<Instant>,
    planning: Job<Result<Plan, String>>,
    removing: Job<Result<(), String>>,
    removed: Option<String>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Place {
    #[default]
    Defaults,
    Startup,
    Media,
    Installed,
}

/// The open form for a new startup app.
#[derive(Default)]
struct Adding {
    apps: Vec<App>,
    search: String,
    name: String,
    command: String,
}

impl Apps {
    pub fn ask(&mut self, app: PathBuf) {
        self.asked = Some(app);
        self.followed = None;
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        self.defaults_card(ui);
        self.startup_card(ui);
        self.media_card(ui);
        self.installed_card(ui);
    }

    fn update(&mut self, ui: &Ui) {
        if self.seen.is_none_or(|seen| seen.elapsed() > AWAY) && !self.change.busy() {
            self.read(ui);
        }
        self.seen = Some(Instant::now());
        // Keeps `seen` fresh while nothing moves on the page.
        ui.ctx().request_repaint_after(AWAY / 2);

        if let Some(roles) = self.roles.finished() {
            self.role_list = Some(roles);
        }
        if let Some(on) = self.window.finished() {
            self.window_on = Some(on);
        }
        if let Some(startup) = self.startup.finished() {
            self.startup_list = Some(startup);
        }
        if let Some(media) = self.media.finished() {
            self.media_now = media;
        }
        if let Some(installed) = self.installed.finished() {
            self.installed_list = Some(installed.into_iter().map(|app| painted(ui, app)).collect());
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.read(ui);
        }
        if let Some(result) = self.planning.finished() {
            match result {
                Ok(plan) => {
                    if let Some(removal) = &mut self.removal {
                        removal.plan = Some(plan);
                    }
                    self.followed = self.followed.map(|_| Instant::now());
                }
                Err(error) => {
                    self.removal = None;
                    self.fail(Place::Installed, error);
                }
            }
        }
        if let Some(result) = self.removing.finished() {
            let name = self
                .removal
                .take()
                .and_then(|removal| self.name_of(&removal.path));
            match result {
                Ok(()) => {
                    self.removed = name.map(|name| format!("{name} was removed."));
                    // Search filled this in, and nothing is left to find.
                    if self.followed.take().is_some() {
                        self.search.clear();
                    }
                }
                Err(error) => self.fail(Place::Installed, error),
            }
            self.read(ui);
        }
    }

    fn read(&mut self, ui: &Ui) {
        self.roles.start(ui, native::roles);
        self.window.start(ui, native::file_window_on);
        self.startup.start(ui, native::startup);
        self.media.start(ui, native::media);
        let edge = (ICON * ui.ctx().pixels_per_point()).round() as u32;
        self.installed.start(ui, move || native::installed(edge));
    }

    fn fail(&mut self, place: Place, error: String) {
        self.place = place;
        self.error = Some(error);
    }

    fn save(
        &mut self,
        ui: &Ui,
        place: Place,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        self.place = place;
        self.error = None;
        self.change.start(ui, work);
    }

    fn problem(&self, ui: &mut Ui, place: Place) {
        if self.place == place
            && let Some(error) = &self.error
        {
            center::warning(ui, error);
        }
    }

    fn name_of(&self, path: &std::path::Path) -> Option<String> {
        self.installed_list
            .iter()
            .flatten()
            .find(|one| one.app.path == path)
            .map(|one| one.app.name.clone())
    }

    fn defaults_card(&mut self, ui: &mut Ui) {
        settings_card(ui, "Default apps", None, |ui| {
            self.problem(ui, Place::Defaults);
            let Some(roles) = &self.role_list else {
                return center::waiting(ui, "Reading your apps");
            };
            let mut chosen = None;
            for role in roles {
                let current = role.current.as_ref();
                if let Some(app) = pick(ui, role.name, current, &role.apps) {
                    chosen = Some((role.job, app.clone()));
                }
            }
            if let Some((job, app)) = chosen
                && !self.change.busy()
            {
                // Shown at once. Reading again corrects it if this fails.
                for role in self.role_list.iter_mut().flatten() {
                    if role.job == job {
                        role.current = Some(app.clone());
                    }
                }
                self.save(ui, Place::Defaults, move || native::choose(job, &app.id));
            }
            self.window_row(ui);
        });
    }

    /// In our own session the window is always ours.
    fn window_row(&mut self, ui: &mut Ui) {
        let Some(mut on) = self.window_on.filter(|_| !crate::session::own()) else {
            return;
        };
        let name = "Use our open and save window in other apps";
        let detail = "Apps that ask the desktop for one show it after you sign in again.";
        let changed = center::row(ui, name, detail, |ui| {
            let before = on;
            center::switch(ui, &mut on, name);
            on != before
        });
        if changed && !self.change.busy() {
            self.window_on = Some(on);
            self.save(ui, Place::Defaults, move || native::use_file_window(on));
        }
    }

    fn startup_card(&mut self, ui: &mut Ui) {
        settings_card(
            ui,
            "Startup apps",
            Some("These start when you sign in."),
            |ui| {
                self.problem(ui, Place::Startup);
                let Some(list) = self.startup_list.clone() else {
                    return center::waiting(ui, "Reading your startup apps");
                };
                if list.is_empty() {
                    center::muted(ui, "Nothing starts by itself.");
                }
                for entry in &list {
                    self.startup_row(ui, entry);
                }
                if self.adding.is_some() {
                    self.add_form(ui);
                } else if ui
                    .add(Button::secondary(Icon::Plus, "Add an app"))
                    .clicked()
                {
                    self.adding = Some(Adding {
                        apps: native::startable(),
                        ..Default::default()
                    });
                }
            },
        );
    }

    fn startup_row(&mut self, ui: &mut Ui, entry: &Startup) {
        let asked = self.dropping.as_ref() == Some(&entry.file);
        center::question(ui, ("startup", &entry.file), asked, |ui| {
            if asked {
                self.ask_drop(ui, entry);
            } else {
                self.startup_controls(ui, entry);
            }
        });
    }

    fn ask_drop(&mut self, ui: &mut Ui, entry: &Startup) {
        let (yes, no) = center::row(ui, &format!("Remove {}?", entry.name), "", |ui| {
            let no = ui.add(Button::secondary(Icon::Close, "Cancel")).clicked();
            let yes = ui.add(Button::primary(Icon::Trash, "Remove")).clicked();
            (yes, no)
        });
        if yes || no {
            self.dropping = None;
        }
        if yes {
            let file = entry.file.clone();
            self.save(ui, Place::Startup, move || native::remove_startup(&file));
        }
    }

    fn startup_controls(&mut self, ui: &mut Ui, entry: &Startup) {
        let file = entry.file.clone();
        let mut on = entry.on;
        let mut delay = entry.delay;
        let mut drop = false;
        center::row(ui, &entry.name, &entry.detail, |ui| {
            center::switch(ui, &mut on, &format!("Start {}", entry.name));
            if entry.own {
                let label = format!("Remove {}", entry.name);
                drop = ui.add(Button::icon(Icon::Trash, &label)).clicked();
            }
            if entry.on {
                ComboBox::from_id_salt(("delay", &entry.file))
                    .width(120.)
                    .selected_text(wait(entry.delay))
                    .show_ui(ui, |ui| {
                        for seconds in DELAYS {
                            ui.selectable_value(&mut delay, seconds, wait(seconds));
                        }
                    });
            }
        });
        if drop {
            self.dropping = Some(entry.file.clone());
        }
        if self.change.busy() {
            return;
        }
        if on != entry.on {
            for one in self.startup_list.iter_mut().flatten() {
                if one.file == file {
                    one.on = on;
                }
            }
            self.save(ui, Place::Startup, move || native::set_startup(&file, on));
        } else if delay != entry.delay {
            self.save(ui, Place::Startup, move || native::set_delay(&file, delay));
        }
    }

    fn add_form(&mut self, ui: &mut Ui) {
        let Some(form) = &mut self.adding else {
            return;
        };
        ui.separator();
        ui.label("Choose an app");
        let field = wiz_ui::text_edit(ui, &mut form.search).hint_text("Search your apps");
        ui.add(field);
        let wanted = form.search.trim().to_lowercase();
        let mut added = None;
        if !wanted.is_empty() {
            let found = form
                .apps
                .iter()
                .filter(|app| app.name.to_lowercase().contains(&wanted))
                .take(6);
            for app in found {
                let add = center::row(ui, &app.name, "", |ui| {
                    ui.add(Button::secondary(Icon::Plus, "Add")).clicked()
                });
                if add {
                    added = Some(app.id.clone());
                }
            }
        }
        ui.label("Or enter a command");
        let mut typed = false;
        ui.horizontal(|ui| {
            let name = wiz_ui::text_edit(ui, &mut form.name).hint_text("Name");
            ui.add(name.desired_width(130.));
            let command = wiz_ui::text_edit(ui, &mut form.command).hint_text("Command");
            ui.add(command.desired_width(230.));
            let ready = !form.name.trim().is_empty() && !form.command.trim().is_empty();
            typed = ui
                .add_enabled(ready, Button::secondary(Icon::Plus, "Add command"))
                .clicked();
        });
        let cancel = ui.add(Button::secondary(Icon::Close, "Cancel")).clicked();
        if let Some(id) = added {
            self.adding = None;
            self.save(ui, Place::Startup, move || native::add_startup(&id));
        } else if typed {
            let (name, command) = (form.name.clone(), form.command.clone());
            self.save(ui, Place::Startup, move || {
                native::add_command(&name, &command)
            });
            self.adding = None;
        } else if cancel {
            self.adding = None;
        }
    }

    fn media_card(&mut self, ui: &mut Ui) {
        let Some(media) = self.media_now.clone() else {
            return;
        };
        settings_card(ui, "When you connect a device", None, |ui| {
            self.problem(ui, Place::Media);
            let mut wanted = media.clone();
            switch_row(ui, "Make drives ready to use", &mut wanted.mount);
            switch_row(ui, "Open their folder", &mut wanted.open);
            let mut ask = !wanted.never;
            switch_row(ui, "Ask or open an app for what is on them", &mut ask);
            wanted.never = !ask;
            let mut change = None;
            for (key, old, new) in [
                (native::MOUNT, media.mount, wanted.mount),
                (native::OPEN, media.open, wanted.open),
                (native::NEVER, media.never, wanted.never),
            ] {
                if old != new {
                    change = Some((key, new));
                }
            }
            if let Some((key, on)) = change
                && !self.change.busy()
            {
                self.media_now = Some(wanted);
                self.save(ui, Place::Media, move || native::set_media(key, on));
            }
            if media.never {
                return;
            }
            let pressed = center::more(ui, self.more_media, |ui| {
                for content in &media.contents {
                    let mut action = content.action.clone();
                    center::row(ui, content.name, "", |ui| {
                        ComboBox::from_id_salt(content.kind)
                            .width(210.)
                            .selected_text(label_of(&content.action))
                            .show_ui(ui, |ui| {
                                let apps = content.apps.iter().cloned().map(Action::App);
                                for one in [Action::Ask, Action::Nothing, Action::Folder]
                                    .into_iter()
                                    .chain(apps)
                                {
                                    let label = label_of(&one).to_owned();
                                    ui.selectable_value(&mut action, one, label);
                                }
                            });
                    });
                    if action != content.action && !self.change.busy() {
                        let kind = content.kind;
                        for one in self.media_now.iter_mut().flat_map(|m| &mut m.contents) {
                            if one.kind == kind {
                                one.action = action.clone();
                            }
                        }
                        self.save(ui, Place::Media, move || native::set_content(kind, &action));
                    }
                }
            });
            if pressed {
                self.more_media = !self.more_media;
            }
        });
    }

    fn installed_card(&mut self, ui: &mut Ui) {
        settings_card(ui, "Installed apps", None, |ui| {
            if self.removing.busy() {
                center::waiting(ui, "Removing the app. It may ask for your password.");
            } else if let Some(removed) = &self.removed {
                center::muted(ui, removed);
            }
            self.problem(ui, Place::Installed);
            let Some(list) = self.installed_list.take() else {
                return center::waiting(ui, "Reading your apps");
            };
            self.answer_search(ui, &list);
            let field = wiz_ui::text_edit(ui, &mut self.search).hint_text("Search your apps");
            ui.add(field.id(Id::new("installed-apps-search")));
            let wanted = self.search.trim().to_lowercase();
            let found: Vec<_> = list
                .iter()
                .filter(|one| one.app.name.to_lowercase().contains(&wanted))
                .collect();
            if found.is_empty() {
                center::muted(ui, "No app has this name.");
            }
            let shown = if self.all { found.len() } else { FIRST };
            for one in found.iter().take(shown) {
                self.installed_row(ui, one);
            }
            if found.len() > shown
                && ui
                    .add(Button::secondary(
                        Icon::More,
                        &format!("Show all {} apps", found.len()),
                    ))
                    .clicked()
            {
                self.all = true;
            }
            self.installed_list = Some(list);
        });
    }

    /// Finds the app that search asked to remove, and asks about it.
    fn answer_search(&mut self, ui: &Ui, list: &[Installed]) {
        if self.asked.is_none() || self.planning.busy() || self.removing.busy() {
            return;
        }
        let Some(path) = self.asked.take() else {
            return;
        };
        self.removal = None;
        match list.iter().find(|one| one.app.path == path) {
            Some(one) => {
                self.search.clone_from(&one.app.name);
                self.ask_removal(ui, &one.app);
                self.followed = Some(Instant::now());
            }
            None => self.fail(
                Place::Installed,
                "This app was not found in the list.".into(),
            ),
        }
    }

    fn ask_removal(&mut self, ui: &Ui, app: &native::Installed) {
        self.error = None;
        self.removed = None;
        self.removal = Some(Removal {
            path: app.path.clone(),
            source: app.source.clone(),
            plan: None,
        });
        if app.source == Source::System {
            let path = app.path.clone();
            self.planning.start(ui, move || native::plan(&path));
        }
    }

    fn installed_row(&mut self, ui: &mut Ui, one: &Installed) {
        let app = &one.app;
        let asking = self
            .removal
            .as_ref()
            .is_some_and(|removal| removal.path == app.path);
        let free = self.removal.is_none() && !self.removing.busy();
        let mut remove = false;
        let row = ui.horizontal(|ui| {
            match &one.icon {
                Some(icon) => {
                    let source = SizedTexture::new(icon.id(), vec2(ICON, ICON));
                    ui.add(Image::from_texture(source));
                }
                None => {
                    let (rect, _) = ui.allocate_exact_size(vec2(ICON, ICON), Sense::hover());
                    let ink = wiz_ui::palette(ui.ctx()).muted;
                    wiz_ui::icons::paint(ui.painter(), rect.shrink(3.), Icon::File, ink, ink);
                }
            }
            remove = center::row(ui, &app.name, &app.detail, |ui| match app.source {
                Source::Other => {
                    center::muted(ui, "Managed elsewhere");
                    false
                }
                _ => {
                    let label = format!("Remove {}", app.name);
                    ui.add_enabled(free, Button::icon(Icon::Trash, &label))
                        .clicked()
                }
            });
        });
        if remove {
            self.followed = None;
            self.ask_removal(ui, app);
        }
        center::question(ui, ("removal", &app.path), asking, |ui| {
            if asking {
                ui.indent(("removal", &app.path), |ui| self.question(ui, &app.name));
            }
        });
        if asking
            && self
                .followed
                .is_some_and(|since| since.elapsed() < SETTLING)
        {
            let below = ui.min_rect().bottom();
            let seen = row.response.rect.with_max_y(below);
            ui.scroll_to_rect(seen, Some(Align::Center));
            ui.ctx().request_repaint();
        }
    }

    fn question(&mut self, ui: &mut Ui, name: &str) {
        let Some(removal) = &self.removal else {
            return;
        };
        if self.removing.busy() {
            return;
        }
        match (&removal.source, &removal.plan) {
            (Source::System, None) => {
                return center::waiting(ui, "Checking what else would go");
            }
            (Source::System, Some(plan)) => plan_text(ui, &plan.changes),
            (Source::Launcher, _) => center::muted(
                ui,
                "This moves only its menu entry to the Trash. The program itself stays.",
            ),
            _ => center::muted(ui, "Your own files from this app stay."),
        }
        let mut yes = false;
        ui.horizontal(|ui| {
            yes = ui
                .add(Button::primary(Icon::Trash, &format!("Remove {name}")))
                .clicked();
            if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                self.removal = None;
            }
        });
        if yes && let Some(removal) = &self.removal {
            let (path, source, plan) = (
                removal.path.clone(),
                removal.source.clone(),
                removal.plan.clone(),
            );
            self.removing.start(ui, move || match source {
                Source::Flatpak { id, own } => native::remove_flatpak(&id, own),
                Source::Launcher => native::remove_launcher(&path),
                _ => native::remove_package(&plan.ok_or("This app cannot be removed from here.")?),
            });
        }
    }
}

/// The person agrees to exactly this, so nothing is cut short.
fn plan_text(ui: &mut Ui, changes: &[Change]) {
    let names = |wanted: &dyn Fn(&Change) -> bool| {
        changes
            .iter()
            .skip(1)
            .filter(|change| wanted(change))
            .map(|change| change.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let gone = names(&|change| change.kind == ChangeKind::Remove);
    let other = names(&|change| change.kind != ChangeKind::Remove);
    if gone.is_empty() && other.is_empty() {
        center::muted(ui, "Nothing else is removed. Your own files stay.");
        return;
    }
    if !gone.is_empty() {
        center::warning(ui, &format!("This also removes {gone}."));
    }
    if !other.is_empty() {
        center::warning(ui, &format!("This also changes {other}."));
    }
}

fn painted(ui: &Ui, mut app: native::Installed) -> Installed {
    let icon = app.art.take().map(|(pixels, size)| {
        ui.ctx().load_texture(
            format!("app {}", app.path.display()),
            ColorImage::from_rgba_premultiplied(size, &pixels),
            TextureOptions::LINEAR,
        )
    });
    Installed { app, icon }
}

fn wait(seconds: u32) -> String {
    match seconds {
        0 => "At once".into(),
        60 => "After 1 minute".into(),
        _ => format!("After {seconds} s"),
    }
}

fn label_of(action: &Action) -> &str {
    match action {
        Action::Ask => "Ask me",
        Action::Nothing => "Do nothing",
        Action::Folder => "Open the folder",
        Action::App(app) => &app.name,
    }
}

/// The app that was chosen just now.
fn pick<'a>(ui: &mut Ui, name: &str, current: Option<&App>, apps: &'a [App]) -> Option<&'a App> {
    let mut chosen = None;
    center::row(ui, name, "", |ui| {
        ComboBox::from_id_salt(name)
            .width(210.)
            .selected_text(current.map_or("Not chosen", |app| &app.name))
            .show_ui(ui, |ui| {
                for app in apps {
                    let on = Some(&app.name) == current.map(|current| &current.name);
                    if ui.selectable_label(on, &app.name).clicked() && !on {
                        chosen = Some(app);
                    }
                }
            });
    });
    chosen
}
