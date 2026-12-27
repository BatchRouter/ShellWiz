//! Online accounts, and what each one is used for.
#[path = "../linux/pages/online.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::Ui;
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "online",
    title: "Online accounts",
    words: "google microsoft nextcloud mail calendar contacts files cloud sync sign in",
    rows: &[],
    show: |ui, shown| shown.state::<Page>().show(ui),
};

pub fn present() -> bool {
    static FOUND: super::hardware::presence::Presence = super::hardware::presence::Presence::new();
    FOUND.get(native::present)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    Mail,
    Calendar,
    Contacts,
    Files,
}

impl Use {
    const ALL: [Self; 4] = [Self::Mail, Self::Calendar, Self::Contacts, Self::Files];

    /// How the service calls it.
    fn name(self) -> &'static str {
        match self {
            Self::Mail => "Mail",
            Self::Calendar => "Calendar",
            Self::Contacts => "Contacts",
            Self::Files => "Files",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Account {
    path: String,
    provider: String,
    name: String,
    /// The password was changed, or the permission ran out.
    signed_out: bool,
    /// Whoever looks after this computer does not allow changes.
    locked: bool,
    uses: Vec<(Use, bool)>,
}

#[derive(Default)]
struct Page {
    found: Option<Result<Vec<Account>, String>>,
    read: Job<Result<Vec<Account>, String>>,
    change: Job<Result<(), String>>,
    failed: Option<String>,
    counted: Option<u64>,
    /// The account that somebody wants to remove.
    remove: Option<String>,
}

enum Wish {
    Use(String, Use, bool),
    Remove(String),
    SignIn,
}

impl Page {
    fn update(&mut self, ui: &Ui) {
        native::watch();
        if let Some(result) = self.change.finished() {
            self.failed = result.err();
            self.read = Job::default();
            self.counted = None;
        }
        if let Some(found) = self.read.finished() {
            self.found = Some(found);
        }
        let changes = native::changes();
        if !self.read.busy() && self.counted != Some(changes) {
            self.counted = Some(changes);
            self.read.start(ui, native::read);
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let accounts = match &self.found {
            None => return center::waiting(ui, "Looking for accounts"),
            Some(Err(error)) => return center::caution(ui, error),
            Some(Ok(accounts)) => accounts.clone(),
        };
        center::muted(
            ui,
            "Apps for mail, calendars, contacts and files can use these accounts.",
        );
        if let Some(error) = &self.failed {
            center::failed(ui, error);
        }
        let mut wish = None;
        ui.add_enabled_ui(!self.change.busy(), |ui| {
            for account in &accounts {
                ui.push_id(&account.path, |ui| self.account(ui, account, &mut wish));
            }
        });
        settings_card(ui, "Add an account", None, |ui| {
            add(ui, accounts.is_empty(), &mut wish);
        });
        if let Some(wish) = wish {
            self.follow(ui, wish);
        }
    }

    fn account(&mut self, ui: &mut Ui, account: &Account, wish: &mut Option<Wish>) {
        settings_card(ui, &account.provider, Some(&account.name), |ui| {
            if account.signed_out {
                center::row(ui, "You are signed out", "", |ui| {
                    let button = Button::secondary(Icon::Unlock, "Sign in again");
                    if native::window().is_some() && ui.add(button).clicked() {
                        *wish = Some(Wish::SignIn);
                    }
                });
            }
            for &(what, on) in &account.uses {
                center::row(ui, what.name(), "", |ui| {
                    let mut wanted = on;
                    center::switch(ui, &mut wanted, what.name());
                    if wanted != on && !account.locked {
                        *wish = Some(Wish::Use(account.path.clone(), what, wanted));
                    }
                });
            }
            if account.locked {
                center::muted(ui, "This account is set up for you and cannot be changed.");
                return;
            }
            let asked = self.remove.as_ref() == Some(&account.path);
            if !asked && ui.add(Button::quiet(Icon::Trash, "Remove")).clicked() {
                self.remove = Some(account.path.clone());
            }
            center::question(ui, "remove", asked, |ui| {
                if asked {
                    self.ask(ui, account, wish);
                }
            });
        });
    }

    fn ask(&mut self, ui: &mut Ui, account: &Account, wish: &mut Option<Wish>) {
        let text = format!(
            "Remove {} from this computer? Nothing is deleted online.",
            account.name
        );
        center::warning(ui, &text);
        ui.horizontal(|ui| {
            if ui.add(Button::primary(Icon::Trash, "Remove it")).clicked() {
                *wish = Some(Wish::Remove(account.path.clone()));
            }
            if ui.add(Button::quiet(Icon::Back, "Cancel")).clicked() {
                self.remove = None;
            }
        });
    }

    fn follow(&mut self, ui: &Ui, wish: Wish) {
        self.failed = None;
        match wish {
            Wish::Use(path, what, on) => {
                self.change
                    .start(ui, move || native::set_use(&path, what, on));
            }
            Wish::Remove(path) => {
                self.remove = None;
                self.change.start(ui, move || native::remove(&path));
            }
            Wish::SignIn => self.failed = native::sign_in().err(),
        }
    }
}

/// Signing in shows a page of the provider, and only the system may do that.
fn add(ui: &mut Ui, none: bool, wish: &mut Option<Wish>) {
    if none {
        center::muted(ui, "No account is added yet.");
    }
    if native::window().is_none() {
        center::muted(ui, "This system has no window for signing in.");
        return;
    }
    center::muted(
        ui,
        "Signing in opens a window of the system. The account is here when you are done.",
    );
    if ui.add(Button::primary(Icon::Plus, "Sign in")).clicked() {
        *wish = Some(Wish::SignIn);
    }
}
