//! System updates, apps, drivers and firmware.
#[path = "../linux/pages/updates.rs"]
mod native;

use crate::{
    center::{self, Job},
    packages::{Change, ChangeKind, Failure},
};
use eframe::egui::{ComboBox, Ui};
use native::{Activity, Listing, Place, Restart, State, Target, Update};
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
    /// The finished work these other lists belong to.
    seen: Option<u32>,
    apps: Job<Option<Result<Vec<native::App>, String>>>,
    app_list: Option<Result<Vec<native::App>, String>>,
    drivers: Job<Option<Vec<native::Device>>>,
    driver_list: Option<Vec<native::Device>>,
    firmware: Job<Option<Vec<native::Firmware>>>,
    firmware_list: Option<Vec<native::Firmware>>,
    options: Job<native::Options>,
    option: Option<native::Options>,
    saving: Job<Result<(), String>>,
    option_error: Option<String>,
    /// Rare choices stay closed until asked for.
    more: bool,
    /// The package name being typed for the skip list.
    skip: String,
}

impl Updates {
    pub fn show(&mut self, ui: &mut Ui) {
        native::load(STALE);
        let state = native::state();
        self.read_others(ui, &state);
        if !state.activity.free() {
            ui.ctx().request_repaint_after(TICK);
        }

        summary_card(ui, &state);
        let asked = matches!(state.activity, Activity::Confirm(Target::Updates, _));
        center::question(ui, "updates", asked, |ui| {
            if let Activity::Confirm(Target::Updates, changes) = &state.activity {
                settings_card(ui, "These updates change more than the list", None, |ui| {
                    confirm(ui, &Target::Updates, changes);
                });
            }
        });
        if let Some(Ok(listing)) = &state.listing {
            lists(ui, listing);
        }
        self.apps_card(ui, &state);
        self.drivers_card(ui, &state);
        self.firmware_card(ui);
        let Some(options) = self.option.clone() else {
            return;
        };
        if self.saving.busy() {
            center::waiting(ui, "Saving. It may ask for your password.");
        } else if let Some(error) = &self.option_error {
            center::warning(ui, error);
        }
        ui.add_enabled_ui(!self.saving.busy(), |ui| {
            self.automatic_card(ui, &options);
            if center::more(ui, self.more, |ui| self.more_cards(ui, &options)) {
                self.more = !self.more;
            }
        });
    }

    fn save(&mut self, ui: &Ui, work: impl FnOnce() -> Result<(), String> + Send + 'static) {
        self.option_error = None;
        self.saving.start(ui, work);
    }

    /// A switch that saves itself. Nothing is drawn for what the system lacks.
    fn switch(
        &mut self,
        ui: &mut Ui,
        label: &str,
        value: Option<bool>,
        work: fn(bool) -> Result<(), String>,
    ) {
        let Some(value) = value else {
            return;
        };
        let mut wanted = value;
        crate::desktop::switch_row(ui, label, &mut wanted);
        if wanted != value {
            self.save(ui, move || work(wanted));
        }
    }

    fn automatic_card(&mut self, ui: &mut Ui, options: &native::Options) {
        if options.automatic.is_none() && options.check_every.is_none() {
            return;
        }
        settings_card(ui, "Automatic updates", None, |ui| {
            self.switch(
                ui,
                "Install updates automatically",
                options.automatic,
                native::set_automatic,
            );
            self.switch(ui, "Update apps automatically", options.apps, |on| {
                native::set_flag(native::APPS, on)
            });
            self.switch(
                ui,
                "Update desktop add-ons automatically",
                options.add_ons,
                |on| native::set_flag(native::ADD_ONS, on),
            );
            self.switch(
                ui,
                "Remove old kernels automatically",
                options.remove_old,
                native::set_remove_old,
            );
            if let Some(current) = options.check_every {
                let mut chosen = current;
                ui.horizontal(|ui| {
                    ui.label("Look for updates");
                    let list = ComboBox::from_id_salt("check-every")
                        .selected_text(how_often(current))
                        .show_ui(ui, |ui| {
                            for every in [None, Some(120), Some(360), Some(1440), Some(10_080)] {
                                ui.selectable_value(&mut chosen, every, how_often(every));
                            }
                        });
                    crate::access::name(&list.response, "Look for updates");
                });
                if chosen != current {
                    self.save(ui, move || native::set_check_every(chosen));
                }
            }
        });
    }

    fn more_cards(&mut self, ui: &mut Ui, options: &native::Options) {
        if options.quiet.is_some() {
            settings_card(ui, "Notifications about updates", None, |ui| {
                let shown = options.quiet.map(|quiet| !quiet);
                self.switch(ui, "Tell me about updates", shown, |on| {
                    native::set_flag(native::QUIET, !on)
                });
                self.switch(
                    ui,
                    "Only for security and kernel updates",
                    options.security_only,
                    |on| native::set_flag(native::SECURITY_ONLY, on),
                );
            });
        }
        if let Some(skipped) = &options.skipped {
            self.skip_card(ui, skipped);
        }
        if !options.history.is_empty() {
            settings_card(ui, "What was installed", None, |ui| {
                for past in &options.history {
                    center::row(
                        ui,
                        &format!("{}: {}", past.when, past.what),
                        &past.names,
                        |_| {},
                    );
                }
            });
        }
        if options.sources {
            settings_card(ui, "Where updates come from", None, |ui| {
                if ui
                    .add(Button::secondary(Icon::Open, "Open software sources"))
                    .clicked()
                {
                    self.option_error = native::open_sources().err();
                }
            });
        }
    }

    fn skip_card(&mut self, ui: &mut Ui, skipped: &[String]) {
        let about = "These are never offered. A star stands for any letters.";
        settings_card(ui, "Skipped packages", Some(about), |ui| {
            for entry in skipped {
                let stop = center::row(ui, entry, "", |ui| {
                    ui.add(Button::secondary(Icon::Close, "Stop skipping"))
                        .clicked()
                });
                if stop {
                    let left: Vec<_> = skipped.iter().filter(|e| *e != entry).cloned().collect();
                    self.save(ui, move || native::set_skipped(left));
                }
            }
            ui.horizontal(|ui| {
                wiz_ui::text_edit(ui, &mut self.skip)
                    .hint_text("Package name")
                    .desired_width(240_f32.min(ui.available_width()))
                    .show(ui);
                let entry = self.skip.trim().to_owned();
                let usable = native::valid_entry(&entry) && !skipped.contains(&entry);
                if ui
                    .add_enabled(usable, Button::secondary(Icon::Plus, "Skip it"))
                    .clicked()
                {
                    let mut all = skipped.to_vec();
                    all.push(entry);
                    self.skip.clear();
                    self.save(ui, move || native::set_skipped(all));
                }
            });
        });
    }

    fn read_others(&mut self, ui: &Ui, state: &State) {
        if let Some(apps) = self.apps.finished() {
            self.app_list = apps;
        }
        if let Some(drivers) = self.drivers.finished() {
            self.driver_list = drivers;
        }
        if let Some(firmware) = self.firmware.finished() {
            self.firmware_list = firmware;
        }
        if let Some(options) = self.options.finished() {
            self.option = Some(options);
        }
        if let Some(result) = self.saving.finished() {
            self.option_error = result.err();
            self.options.start(ui, native::options);
        }
        if self.saving.busy() {
            ui.ctx().request_repaint_after(TICK);
        }
        if state.activity.free() && self.seen != Some(state.finished) {
            self.seen = Some(state.finished);
            self.apps.start(ui, native::apps);
            self.drivers.start(ui, native::drivers);
            self.firmware.start(ui, native::firmware);
            self.options.start(ui, native::options);
        }
    }

    fn apps_card(&self, ui: &mut Ui, state: &State) {
        let free = state.activity.free();
        let apps = match &self.app_list {
            Some(Ok(apps)) if !apps.is_empty() => apps,
            Some(Err(error)) => {
                return settings_card(ui, "App updates", None, |ui| center::muted(ui, error));
            }
            // Nothing left to list, but how the update ended is still news.
            _ => {
                if state.place == Place::Apps && (state.done.is_some() || !free) {
                    settings_card(ui, "App updates", None, |ui| {
                        outcome(ui, state, Place::Apps)
                    });
                }
                return;
            }
        };
        let about = "They may also download shared parts they need.";
        settings_card(ui, "App updates", Some(about), |ui| {
            outcome(ui, state, Place::Apps);
            let update = ui
                .add_enabled(free, Button::secondary(Icon::Check, "Update apps"))
                .clicked();
            if update {
                native::update_apps(apps.clone());
            }
            for app in apps.iter().take(MOST_ROWS) {
                center::row(ui, &app.name, &app.version, |_| {});
            }
        });
    }

    fn drivers_card(&self, ui: &mut Ui, state: &State) {
        let free = state.activity.free();
        let Some(devices) = &self.driver_list else {
            return;
        };
        settings_card(ui, "Drivers", None, |ui| {
            // Next to the button that was pressed, not at the top of the page.
            outcome(ui, state, Place::Drivers);
            let question = match &state.activity {
                Activity::Confirm(target, changes) if *target != Target::Updates => {
                    Some((target, changes))
                }
                _ => None,
            };
            center::question(ui, "driver", question.is_some(), |ui| {
                if let Some((target, changes)) = question {
                    ui.label(driver_question(target));
                    confirm(ui, target, changes);
                }
            });
            if devices.is_empty() {
                center::muted(ui, "This computer needs no other drivers.");
            }
            for device in devices {
                ui.label(&device.name);
                if let Some(uses) = &device.uses {
                    center::muted(ui, &format!("Runs with {uses} now"));
                }
                for driver in &device.drivers {
                    let mut about = vec![if driver.free {
                        "Open source"
                    } else {
                        "From the maker"
                    }];
                    if driver.recommended {
                        about.push("recommended");
                    }
                    if driver.installed {
                        about.push("installed");
                    }
                    let install = center::row(ui, &driver.package, &about.join(", "), |ui| {
                        !driver.installed
                            && ui
                                .add_enabled(free, Button::secondary(Icon::Check, "Install"))
                                .clicked()
                    });
                    if install {
                        native::prepare_driver(driver.package.clone());
                    }
                }
                without_driver(ui, device, free);
            }
        });
    }

    fn firmware_card(&self, ui: &mut Ui) {
        let Some(firmware) = &self.firmware_list else {
            return;
        };
        settings_card(ui, "Firmware", None, |ui| {
            if firmware.is_empty() {
                center::muted(ui, "No newer firmware is known for this computer.");
                return;
            }
            center::muted(
                ui,
                "Newer firmware is available. It cannot be installed from here yet, so use the firmware updater.",
            );
            for device in firmware {
                center::row(ui, &device.device, &device.version, |_| {});
            }
        });
    }
}

fn summary_card(ui: &mut Ui, state: &State) {
    settings_card(ui, "Updates", None, |ui| {
        let listing = match &state.listing {
            Some(Ok(listing)) => Some(listing),
            Some(Err(error)) => {
                center::muted(ui, error);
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
        outcome(ui, state, Place::Updates);
        match state.restart {
            Some(Restart::Computer) => {
                center::warning(ui, "Restart the computer to finish installing.");
            }
            Some(Restart::Session) => {
                center::warning(ui, "Sign out and in again to finish installing.");
            }
            None => {}
        }
        let waiting = listing.is_some_and(|listing| !listing.ready.is_empty());
        if waiting
            && state.activity == Activity::Idle
            && ui
                .add(Button::primary(Icon::Check, "Install all"))
                .clicked()
        {
            native::install_updates(Vec::new());
        }
    });
}

/// What runs and how it ended, shown in the card it belongs to.
fn outcome(ui: &mut Ui, state: &State, place: Place) {
    if state.place != place {
        return;
    }
    progress(ui, &state.activity);
    match &state.failure {
        Some(Failure::Busy) => {
            center::warning(ui, "Another program is installing software.");
            if ui
                .add(Button::secondary(Icon::Refresh, "Try again"))
                .clicked()
            {
                native::check();
            }
        }
        Some(Failure::Other(text)) => center::warning(ui, text),
        None => {}
    }
    if let Some(done) = state.done {
        center::muted(ui, done);
    }
}

fn driver_question(target: &Target) -> String {
    match target {
        Target::Driver(packages) => format!("Install {}?", packages.join(" and ")),
        Target::NoDriver { own: true } => "Go back to the driver of the system?".into(),
        _ => "Take this driver away? The device may stop working without it.".into(),
    }
}

/// The way back from the drivers that were added.
fn without_driver(ui: &mut Ui, device: &native::Device, free: bool) {
    let added = !device.added().is_empty();
    let (title, detail, button) = if device.own {
        let button = Button::secondary(Icon::Back, "Go back to it");
        ("Driver of the system", "Open source", button)
    } else {
        let button = Button::secondary(Icon::Trash, "Take away");
        ("No added driver", "The device may stop working", button)
    };
    if !added && !device.own {
        return;
    }
    let back = center::row(ui, title, detail, |ui| {
        added && ui.add_enabled(free, button).clicked()
    });
    if back {
        native::prepare_removal(device);
    }
}

fn progress(ui: &mut Ui, activity: &Activity) {
    match activity {
        Activity::Checking => center::waiting(ui, "Checking for updates"),
        Activity::Preparing => center::waiting(ui, "Working out what will happen"),
        Activity::UpdatingApps => center::waiting(ui, "Updating apps"),
        Activity::InstallingDriver => {
            center::waiting(ui, "Changing the driver. It may ask for your password.")
        }
        Activity::Installing { waiting: true, .. } => center::waiting(
            ui,
            "Another program is installing software. This starts when it is done.",
        ),
        Activity::Installing { percent, item, .. } => {
            if item.is_empty() {
                center::waiting(ui, "Installing updates. It may ask for your password.");
            } else {
                center::waiting(ui, &format!("Installing {item}"));
            }
            if let Some(percent) = percent {
                wiz_ui::progress(ui, "Installing", f32::from(*percent) / 100.);
                center::muted(ui, &format!("{percent} %"));
            }
        }
        Activity::Idle | Activity::Reading | Activity::Confirm(..) => {}
    }
}

fn confirm(ui: &mut Ui, target: &Target, changes: &[Change]) {
    if *target != Target::Updates {
        center::muted(ui, "The computer must be restarted afterwards.");
    }
    // Removals first, because they are what can be lost.
    for (kind, heading) in [
        (ChangeKind::Remove, "Will be removed"),
        (ChangeKind::Downgrade, "Will go back to an older version"),
        (ChangeKind::Install, "Will be added"),
        (ChangeKind::Update, "Will also be updated"),
        (ChangeKind::Other, "Will also be changed"),
    ] {
        let names: Vec<_> = changes
            .iter()
            .filter(|change| change.kind == kind)
            .map(|change| format!("{} {}", change.name, change.version))
            .collect();
        if names.is_empty() {
            continue;
        }
        if kind == ChangeKind::Remove {
            center::warning(ui, heading);
        } else {
            ui.label(heading);
        }
        // Never cut short: the person agrees to exactly this.
        center::muted(ui, &names.join(", "));
    }
    ui.horizontal(|ui| {
        let yes = match target {
            Target::Updates | Target::Driver(_) => Button::primary(Icon::Check, "Install"),
            Target::NoDriver { own: true } => Button::primary(Icon::Back, "Go back"),
            Target::NoDriver { own: false } => Button::primary(Icon::Trash, "Take away"),
        };
        if ui.add(yes).clicked() {
            match target {
                Target::Updates => native::install_updates(changes.to_vec()),
                Target::Driver(packages) => {
                    native::install_driver(packages.clone(), changes.to_vec());
                }
                Target::NoDriver { own } => native::remove_drivers(*own, changes.to_vec()),
            }
        }
        if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
            native::cancel_confirm();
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
