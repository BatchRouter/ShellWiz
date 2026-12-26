//! The person's own account and the other accounts.
#[path = "../linux/pages/accounts.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::{
    self, Align, ColorImage, ComboBox, Id, Image, Key, TextureHandle, TextureOptions, Ui, vec2,
};
use native::secret::MOST_CHARACTERS;
pub(crate) use native::secret::{Secret, check_own};
use native::{Account, Change, Picture, Status};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "accounts",
    title: "Accounts",
    words: "user name picture password administrator sign-in login family add",
    rows: &[],
    show: |ui, shown| shown.state::<Accounts>().show(ui),
};

#[path = "accounts/details.rs"]
mod details;
#[path = "accounts/fingers.rs"]
mod fingers;
#[path = "accounts/groups.rs"]
mod groups;

const READ_INTERVAL: Duration = Duration::from_secs(5);
const MOST_GROUPS: usize = 8;

/// The one question or form that is open. Opening another drops it, which
/// wipes any password in it.
#[derive(Default)]
enum Form {
    #[default]
    None,
    Password {
        current: Secret,
        new: Secret,
        repeat: Secret,
    },
    Reset {
        uid: u32,
        new: Secret,
        repeat: Secret,
    },
    Remove {
        uid: u32,
        files: bool,
    },
    /// Giving up one's own administrator right.
    Demote(u32),
    Pictures(u32),
    Add {
        real_name: String,
        name: String,
        /// The person wrote the user name, so it is no longer suggested.
        typed: bool,
        admin: bool,
    },
    RenameGroup(String, String),
    RemoveGroup(String),
}

enum Act {
    Change(Change),
    Password,
    Reset,
    ChooseFile(u32),
}

#[derive(Default)]
pub struct Accounts {
    status: Option<Result<(u32, Status), String>>,
    read: Job<Result<(u32, Status), String>>,
    last_read: Option<Instant>,
    change: Job<Result<(), String>>,
    /// What to say when the running change succeeds.
    success: &'static str,
    done: Option<&'static str>,
    error: Option<String>,
    picker: Job<Result<Option<PathBuf>, String>>,
    picking_for: u32,
    stock_read: Job<Vec<Picture>>,
    stock: Option<Vec<Picture>>,
    textures: HashMap<String, (Vec<u8>, TextureHandle)>,
    form: Form,
    /// The other account that is opened.
    managing: Option<u32>,
    /// The account whose groups are listed.
    groups_of: Option<u32>,
    group_search: String,
    all_groups: bool,
    new_group: String,
    /// A full name being edited.
    renaming: Option<(u32, String)>,
    drawn: u64,
    /// A change failed, so the reason is scrolled into view.
    reveal: bool,
    fingers: fingers::Fingers,
}

impl Accounts {
    pub fn show(&mut self, ui: &mut Ui) {
        // Coming back to the page finds no half typed password waiting.
        let pass = ui.ctx().cumulative_pass_nr();
        if pass != self.drawn && pass != self.drawn + 1 {
            self.form = Form::None;
        }
        self.drawn = pass;
        self.update(ui);
        let (me, status) = match &self.status {
            Some(Ok((me, status))) => (*me, status.clone()),
            Some(Err(error)) => return center::muted(ui, error),
            None => return center::waiting(ui, "Reading the accounts"),
        };
        // The button that failed may have been far down the page.
        if std::mem::take(&mut self.reveal) {
            ui.scroll_to_cursor(Some(Align::TOP));
        }
        if self.change.busy() {
            center::waiting(ui, "Waiting for the system. It may ask for a password.");
        } else if let Some(error) = &self.error {
            center::warning(ui, error);
        } else if let Some(done) = self.done {
            center::muted(ui, done);
        }
        let mut act = None;
        let idle = !self.change.busy() && !self.picker.busy();
        ui.add_enabled_ui(idle, |ui| {
            if let Some(account) = status.accounts.iter().find(|a| a.uid == me) {
                self.own(ui, &status, account, &mut act);
                self.fingers.show(ui);
            }
            self.others(ui, &status, me, &mut act);
            self.add(ui, &status, &mut act);
            self.group_card(ui, &status, &mut act);
        });
        if let Some(act) = act {
            self.perform(ui, act);
        }
    }

    fn update(&mut self, ui: &Ui) {
        if let Some(status) = self.read.finished() {
            self.status = Some(status);
        }
        if let Some(result) = self.change.finished() {
            self.reveal = result.is_err();
            self.done = result.is_ok().then_some(self.success);
            self.error = result.err();
            self.renaming = None;
            self.last_read = None;
        }
        if let Some(picked) = self.picker.finished() {
            match picked {
                Ok(Some(path)) => {
                    self.start(ui, "The picture was changed.", {
                        let change = Change::Picture(self.picking_for, path);
                        move || native::change(&change)
                    });
                }
                Ok(None) => {}
                Err(error) => self.error = Some(error),
            }
        }
        if let Some(stock) = self.stock_read.finished() {
            self.stock = Some(stock);
        }
        if !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            self.read.start(ui, native::read);
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);
    }

    fn start(
        &mut self,
        ui: &Ui,
        success: &'static str,
        work: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) {
        self.success = success;
        self.done = None;
        self.error = None;
        self.change.start(ui, work);
    }

    fn perform(&mut self, ui: &Ui, act: Act) {
        match act {
            Act::Change(change) => {
                let success = match change {
                    Change::Add { .. } => "The account was added.",
                    Change::Remove { .. } => "The account was removed.",
                    Change::Automatic(..) => "Saved. It applies at the next start.",
                    Change::Member { .. } => "Saved. It applies at their next sign-in.",
                    _ => "Saved.",
                };
                self.form = Form::None;
                self.start(ui, success, move || native::change(&change));
            }
            // The passwords move into the job, which wipes them when done.
            Act::Password => {
                if let Form::Password { current, new, .. } = std::mem::take(&mut self.form) {
                    self.start(ui, "Your password was changed.", move || {
                        native::secret::change_own(&current, &new).map_err(str::to_owned)
                    });
                }
            }
            Act::Reset => {
                if let Form::Reset { uid, new, .. } = std::mem::take(&mut self.form) {
                    self.start(ui, "The password was changed.", move || {
                        native::reset_password(uid, &new)
                    });
                }
            }
            Act::ChooseFile(uid) => {
                self.form = Form::None;
                self.picking_for = uid;
                self.picker.start(ui, native::choose_picture);
            }
        }
    }

    fn texture(&mut self, ui: &Ui, picture: &Picture) -> TextureHandle {
        if let Some((pixels, texture)) = self.textures.get(&picture.path)
            && *pixels == picture.pixels
        {
            return texture.clone();
        }
        let size = native::SHOWN_SIZE as usize;
        let image = ColorImage::from_rgba_unmultiplied([size, size], &picture.pixels);
        let texture = ui
            .ctx()
            .load_texture(&picture.path, image, TextureOptions::LINEAR);
        self.textures.insert(
            picture.path.clone(),
            (picture.pixels.clone(), texture.clone()),
        );
        texture
    }

    /// The picture and name line of an account.
    fn heading<R>(
        &mut self,
        ui: &mut Ui,
        status: &Status,
        account: &Account,
        controls: impl FnOnce(&mut Ui) -> R,
    ) -> R {
        let texture = status
            .pictures
            .iter()
            .find(|picture| picture.path == account.icon)
            .map(|picture| self.texture(ui, picture));
        ui.horizontal(|ui| {
            let size = vec2(32., 32.);
            match texture {
                Some(texture) => {
                    ui.add(
                        Image::new(&texture)
                            .fit_to_exact_size(size)
                            .corner_radius(16),
                    );
                }
                None => {
                    ui.add_space(size.x + ui.spacing().item_spacing.x);
                }
            }
            center::row(ui, account.title(), &detail(account), controls)
        })
        .inner
    }

    fn add(&mut self, ui: &mut Ui, status: &Status, act: &mut Option<Act>) {
        settings_card(ui, "Add an account", None, |ui| {
            let Form::Add {
                real_name,
                name,
                typed,
                admin,
            } = &mut self.form
            else {
                if ui
                    .add(Button::secondary(Icon::Plus, "New account"))
                    .clicked()
                {
                    self.form = Form::Add {
                        real_name: String::new(),
                        name: String::new(),
                        typed: false,
                        admin: false,
                    };
                }
                return;
            };
            ui.label("Full name");
            let full = wiz_ui::text_edit(ui, real_name)
                .id_salt("new full name")
                .char_limit(100)
                .desired_width(320.)
                .show(ui)
                .response;
            if full.changed() && !*typed {
                *name = suggestion(real_name);
            }
            ui.label("User name");
            let short = wiz_ui::text_edit(ui, name)
                .id_salt("new user name")
                .char_limit(32)
                .desired_width(320.)
                .show(ui)
                .response;
            *typed |= short.changed();
            crate::desktop::switch_row(ui, "Administrator", admin);
            let taken = status.accounts.iter().any(|a| a.name == *name);
            let problem =
                native::name_problem(name).or_else(|| taken.then_some("That user name is taken."));
            if let Some(problem) = problem
                && !name.is_empty()
            {
                center::warning(ui, problem);
            }
            center::muted(
                ui,
                "They choose a password when they first sign in. Until then, anyone at \
                 this computer can open the account and choose it.",
            );
            let mut cancel = false;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        problem.is_none(),
                        Button::primary(Icon::Plus, "Add account"),
                    )
                    .clicked()
                {
                    *act = Some(Act::Change(Change::Add {
                        name: name.clone(),
                        real_name: real_name.trim().to_owned(),
                        admin: *admin,
                    }));
                }
                cancel = ui.add(Button::quiet(Icon::Back, "Cancel")).clicked();
            });
            if cancel {
                self.form = Form::None;
            }
        });
    }
}

fn automatic(ui: &mut Ui, account: &Account, label: &str, act: &mut Option<Act>) {
    let Some(on) = account.automatic else { return };
    let mut value = on;
    crate::desktop::switch_row(ui, label, &mut value);
    if value != on {
        *act = Some(Act::Change(Change::Automatic(account.uid, value)));
    }
    if on {
        center::muted(
            ui,
            "Anyone who starts this computer gets in without a password.",
        );
    }
}

/// A labelled password box. Its undo history would keep copies, so it is
/// emptied. True when Enter was pressed in it.
pub(super) fn secret_box(ui: &mut Ui, id: &str, label: &str, secret: &mut Secret) -> bool {
    center::row(ui, label, "", |ui| {
        let output = wiz_ui::text_edit(ui, secret.buffer())
            .id(Id::new(id))
            .password(true)
            .char_limit(MOST_CHARACTERS)
            .desired_width(280.)
            .show(ui);
        let mut state = output.state;
        state.clear_undoer();
        state.store(ui.ctx(), output.response.id);
        output.response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
    })
}

/// Whether the two new passwords can be used, saying so when they differ.
fn matching(ui: &mut Ui, new: &Secret, repeat: &Secret) -> bool {
    if !repeat.is_empty() && new.text() != repeat.text() {
        center::warning(ui, "The two new passwords are different.");
    }
    if !new.typable() {
        center::warning(ui, "A password has a character that cannot be typed.");
    }
    !new.is_empty() && new.typable() && new.text() == repeat.text()
}

fn type_name(admin: bool) -> &'static str {
    if admin { "Administrator" } else { "Standard" }
}

fn detail(account: &Account) -> String {
    let mut detail = format!("{}, {}", account.name, type_name(account.admin));
    if account.password_mode == native::SET_AT_LOGIN {
        detail.push_str(", no password until first sign-in");
    } else if account.locked {
        detail.push_str(", locked");
    }
    detail
}

/// Exactly what a removal takes away.
fn loss(account: &Account, files: bool) -> String {
    let (name, home) = (&account.name, &account.home);
    if files {
        format!(
            "The account {name} is removed, and everything in {home} is deleted: \
             documents, pictures, downloads and settings. This cannot be undone."
        )
    } else {
        format!(
            "The account {name} is removed and can no longer sign in. \
             Its files stay in {home}."
        )
    }
}

/// A user name from the first name, in the letters every system takes.
fn suggestion(real_name: &str) -> String {
    real_name
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .chars()
        .filter_map(|c| match c.to_lowercase().next()? {
            'å' | 'ä' | 'á' | 'à' => Some('a'),
            'ö' | 'ø' | 'ó' => Some('o'),
            'é' | 'è' => Some('e'),
            'ü' | 'ú' => Some('u'),
            c => c.is_ascii_alphanumeric().then_some(c),
        })
        .take(32)
        .collect()
}

#[cfg(test)]
#[path = "accounts/tests.rs"]
mod tests;
