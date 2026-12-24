//! The person's own account and the other accounts.
#[path = "../linux/pages/accounts.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::{
    self, Align, ColorImage, ComboBox, Id, Image, Key, TextureHandle, TextureOptions, Ui, vec2,
};
use native::secret::{MOST_CHARACTERS, Secret};
use native::{Account, Change, Picture, Status};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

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

    fn own(&mut self, ui: &mut Ui, status: &Status, account: &Account, act: &mut Option<Act>) {
        settings_card(ui, "Your account", None, |ui| {
            self.heading(ui, status, account, |_| {});
            self.name(ui, account, act);
            self.picture(ui, account, act);
            if matches!(self.form, Form::Password { .. }) {
                self.password_form(ui, account, act);
            } else if ui
                .add(Button::secondary(Icon::Lock, "Change password"))
                .clicked()
            {
                self.done = None;
                self.error = None;
                self.form = Form::Password {
                    current: Secret::default(),
                    new: Secret::default(),
                    repeat: Secret::default(),
                };
            }
            automatic(
                ui,
                account,
                "Sign in automatically when the computer starts",
                act,
            );
            self.kind(ui, status, account, true, act);
            self.memberships(ui, status, account, act);
        });
    }

    fn others(&mut self, ui: &mut Ui, status: &Status, me: u32, act: &mut Option<Act>) {
        let others: Vec<_> = status.accounts.iter().filter(|a| a.uid != me).collect();
        if others.is_empty() {
            return;
        }
        settings_card(ui, "Other accounts", None, |ui| {
            for account in others {
                ui.push_id(account.uid, |ui| {
                    let open = self.managing == Some(account.uid);
                    let toggled = self.heading(ui, status, account, |ui| {
                        let (icon, label) = if open {
                            (Icon::Close, "Close")
                        } else {
                            (Icon::Settings, "Manage")
                        };
                        ui.add(Button::secondary(icon, label)).clicked()
                    });
                    if toggled {
                        self.managing = (!open).then_some(account.uid);
                        self.form = Form::None;
                    } else if open {
                        ui.indent("managed", |ui| self.manage(ui, status, me, account, act));
                    }
                });
            }
        });
    }

    fn manage(
        &mut self,
        ui: &mut Ui,
        status: &Status,
        me: u32,
        account: &Account,
        act: &mut Option<Act>,
    ) {
        self.kind(ui, status, account, false, act);
        self.name(ui, account, act);
        self.picture(ui, account, act);
        automatic(ui, account, "Sign them in automatically", act);
        if matches!(self.form, Form::Reset { uid, .. } if uid == account.uid) {
            self.reset_form(ui, act);
        } else if account.local
            && ui
                .add(Button::secondary(Icon::Lock, "Set a new password"))
                .clicked()
        {
            self.form = Form::Reset {
                uid: account.uid,
                new: Secret::default(),
                repeat: Secret::default(),
            };
        }
        self.memberships(ui, status, account, act);
        self.removal(ui, status, me, account, act);
    }

    fn name(&mut self, ui: &mut Ui, account: &Account, act: &mut Option<Act>) {
        let mut text = match &self.renaming {
            Some((uid, text)) if *uid == account.uid => text.clone(),
            _ => account.real_name.clone(),
        };
        let mut save = false;
        center::row(ui, "Full name", "", |ui| {
            if text != account.real_name {
                save = ui.add(Button::primary(Icon::Check, "Save")).clicked();
            }
            let field = wiz_ui::text_edit(ui, &mut text)
                .id_salt(("full name", account.uid))
                .char_limit(100)
                .desired_width(240.)
                .show(ui)
                .response;
            if field.changed() {
                self.renaming = Some((account.uid, text.clone()));
            }
            save |= field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        });
        if save && text != account.real_name {
            *act = Some(Act::Change(Change::RealName(account.uid, text)));
        }
    }

    fn picture(&mut self, ui: &mut Ui, account: &Account, act: &mut Option<Act>) {
        let open = matches!(self.form, Form::Pictures(uid) if uid == account.uid);
        let mut toggle = false;
        center::row(ui, "Picture", "", |ui| {
            if ui
                .add(Button::secondary(Icon::Folder, "From a file"))
                .clicked()
            {
                *act = Some(Act::ChooseFile(account.uid));
            }
            toggle = ui
                .add(Button::secondary(Icon::Image, "Ready made"))
                .clicked();
        });
        if toggle {
            self.form = if open {
                Form::None
            } else {
                Form::Pictures(account.uid)
            };
            if self.stock.is_none() && !self.stock_read.busy() {
                self.stock_read.start(ui, native::stock_pictures);
            }
            return;
        }
        if !open {
            return;
        }
        let Some(stock) = self.stock.clone() else {
            return center::waiting(ui, "Reading the pictures");
        };
        if stock.is_empty() {
            return center::muted(ui, "This system has no ready made pictures.");
        }
        ui.horizontal_wrapped(|ui| {
            for picture in &stock {
                let texture = self.texture(ui, picture);
                let image = Image::new(&texture).fit_to_exact_size(vec2(40., 40.));
                if ui.add(egui::Button::image(image)).clicked() {
                    *act = Some(Act::Change(Change::StockPicture(
                        account.uid,
                        picture.path.clone(),
                    )));
                }
            }
        });
    }

    /// Standard or administrator.
    fn kind(
        &mut self,
        ui: &mut Ui,
        status: &Status,
        account: &Account,
        own: bool,
        act: &mut Option<Act>,
    ) {
        if !account.local {
            return center::muted(ui, "This account is managed by your organisation.");
        }
        if let Some(why) = native::keeps_admin(&status.accounts, account) {
            let detail = if own {
                "You are the only administrator."
            } else {
                why
            };
            center::row(ui, "Account type", detail, |ui| ui.label("Administrator"));
            return;
        }
        let mut admin = account.admin;
        center::row(ui, "Account type", "", |ui| {
            ComboBox::from_id_salt(("type", account.uid))
                .width(170.)
                .selected_text(type_name(admin))
                .show_ui(ui, |ui| {
                    for choice in [false, true] {
                        ui.selectable_value(&mut admin, choice, type_name(choice));
                    }
                });
        });
        if admin != account.admin {
            if own && !admin {
                self.form = Form::Demote(account.uid);
            } else {
                *act = Some(Act::Change(Change::Admin(account.uid, admin)));
            }
        }
        if matches!(self.form, Form::Demote(uid) if uid == account.uid) {
            center::warning(
                ui,
                "You will no longer be able to change the system or install software \
                 without another administrator's password.",
            );
            ui.horizontal(|ui| {
                if ui
                    .add(Button::primary(Icon::Check, "Make me a standard user"))
                    .clicked()
                {
                    *act = Some(Act::Change(Change::Admin(account.uid, false)));
                }
                if ui.add(Button::quiet(Icon::Back, "Cancel")).clicked() {
                    self.form = Form::None;
                }
            });
        }
    }

    fn password_form(&mut self, ui: &mut Ui, account: &Account, act: &mut Option<Act>) {
        let Form::Password {
            current,
            new,
            repeat,
        } = &mut self.form
        else {
            return;
        };
        // An account without a password is not asked for one.
        let needs_current = account.password_mode == native::REGULAR;
        let mut entered = false;
        if needs_current {
            entered |= secret_box(ui, "current password", "Current password", current);
        }
        entered |= secret_box(ui, "new password", "New password", new);
        entered |= secret_box(ui, "repeated password", "New password again", repeat);
        let ready = (!needs_current || !current.is_empty()) && matching(ui, new, repeat);
        let mut cancel = false;
        ui.horizontal(|ui| {
            let save = ui
                .add_enabled(ready, Button::primary(Icon::Check, "Change password"))
                .clicked();
            if save || (entered && ready) {
                *act = Some(Act::Password);
            }
            cancel = ui.add(Button::quiet(Icon::Back, "Cancel")).clicked();
        });
        if cancel {
            self.form = Form::None;
        }
    }

    fn reset_form(&mut self, ui: &mut Ui, act: &mut Option<Act>) {
        let Form::Reset { new, repeat, .. } = &mut self.form else {
            return;
        };
        center::muted(
            ui,
            "Passwords they saved on this computer stay locked with their old password.",
        );
        let mut entered = secret_box(ui, "their password", "New password", new);
        entered |= secret_box(ui, "their password again", "New password again", repeat);
        let ready = matching(ui, new, repeat);
        let mut cancel = false;
        ui.horizontal(|ui| {
            let save = ui
                .add_enabled(ready, Button::primary(Icon::Check, "Set password"))
                .clicked();
            if save || (entered && ready) {
                *act = Some(Act::Reset);
            }
            cancel = ui.add(Button::quiet(Icon::Back, "Cancel")).clicked();
        });
        if cancel {
            self.form = Form::None;
        }
    }

    fn removal(
        &mut self,
        ui: &mut Ui,
        status: &Status,
        me: u32,
        account: &Account,
        act: &mut Option<Act>,
    ) {
        if let Some(why) = native::keeps_account(&status.accounts, me, account) {
            return center::muted(ui, why);
        }
        let Form::Remove { uid, files } = &mut self.form else {
            if ui
                .add(Button::secondary(Icon::Trash, "Remove account"))
                .clicked()
            {
                self.form = Form::Remove {
                    uid: account.uid,
                    files: false,
                };
            }
            return;
        };
        if *uid != account.uid {
            self.form = Form::None;
            return;
        }
        let delete = "Also delete their files";
        crate::desktop::switch_row(ui, delete, files);
        let files = *files;
        center::warning(ui, &loss(account, files));
        let mut cancel = false;
        ui.horizontal(|ui| {
            let label = if files {
                "Remove and delete files"
            } else {
                "Remove account"
            };
            if ui.add(Button::primary(Icon::Trash, label)).clicked() {
                *act = Some(Act::Change(Change::Remove {
                    uid: account.uid,
                    files,
                }));
            }
            cancel = ui.add(Button::quiet(Icon::Back, "Cancel")).clicked();
        });
        if cancel {
            self.form = Form::None;
        }
    }

    fn memberships(
        &mut self,
        ui: &mut Ui,
        status: &Status,
        account: &Account,
        act: &mut Option<Act>,
    ) {
        let open = self.groups_of == Some(account.uid);
        let label = if open {
            "Fewer options"
        } else {
            "More options"
        };
        if ui.add(Button::quiet(Icon::ChevronDown, label)).clicked() {
            self.groups_of = (!open).then_some(account.uid);
            self.group_search.clear();
        }
        if !open || !account.local {
            return;
        }
        ui.label("Groups give access to devices and shared things.");
        wiz_ui::text_edit(ui, &mut self.group_search)
            .id_salt(("group search", account.uid))
            .hint_text("Search for a group")
            .desired_width(240.)
            .show(ui);
        let query = self.group_search.trim().to_lowercase();
        // The ones the account is in come first.
        let mut found: Vec<_> = status
            .groups
            .iter()
            .filter(|group| group.name.contains(&query))
            .map(|group| (!account.groups.contains(&group.name), &group.name))
            .collect();
        found.sort();
        let shown = if query.is_empty() {
            found
                .iter()
                .filter(|(out, _)| !out)
                .count()
                .max(MOST_GROUPS)
        } else {
            MOST_GROUPS
        };
        for (out, name) in found.iter().take(shown) {
            let mut member = !out;
            crate::desktop::switch_row(ui, name, &mut member);
            if member == *out {
                *act = Some(Act::Change(Change::Member {
                    uid: account.uid,
                    group: (*name).clone(),
                    on: member,
                }));
            }
        }
        if found.len() > shown {
            center::muted(ui, "Search to see the other groups.");
        }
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

    fn group_card(&mut self, ui: &mut Ui, status: &Status, act: &mut Option<Act>) {
        settings_card(ui, "Groups", None, |ui| {
            let label = if self.all_groups {
                "Fewer options"
            } else {
                "More options"
            };
            if ui.add(Button::quiet(Icon::ChevronDown, label)).clicked() {
                self.all_groups = !self.all_groups;
            }
            if !self.all_groups {
                return;
            }
            for group in status.groups.iter().filter(|group| group.own) {
                ui.push_id(&group.name, |ui| self.group_row(ui, &group.name, act));
            }
            ui.horizontal(|ui| {
                wiz_ui::text_edit(ui, &mut self.new_group)
                    .id_salt("new group")
                    .hint_text("New group name")
                    .char_limit(32)
                    .desired_width(240.)
                    .show(ui);
                let fits = native::group_problem(&self.new_group).is_none();
                if ui
                    .add_enabled(fits, Button::secondary(Icon::Plus, "Add group"))
                    .clicked()
                {
                    let name = std::mem::take(&mut self.new_group);
                    *act = Some(Act::Change(Change::AddGroup(name)));
                }
            });
            if let Some(problem) = native::group_problem(&self.new_group)
                && !self.new_group.is_empty()
            {
                center::warning(ui, problem);
            }
        });
    }

    fn group_row(&mut self, ui: &mut Ui, group: &str, act: &mut Option<Act>) {
        let mut next = None;
        match &mut self.form {
            Form::RenameGroup(old, new) if old == group => {
                ui.horizontal(|ui| {
                    wiz_ui::text_edit(ui, new)
                        .char_limit(32)
                        .desired_width(240.)
                        .show(ui);
                    let fits = native::group_problem(new).is_none() && *new != *old;
                    if ui
                        .add_enabled(fits, Button::primary(Icon::Check, "Rename"))
                        .clicked()
                    {
                        *act = Some(Act::Change(Change::RenameGroup(old.clone(), new.clone())));
                    }
                    if ui.add(Button::quiet(Icon::Back, "Cancel")).clicked() {
                        next = Some(Form::None);
                    }
                });
            }
            Form::RemoveGroup(name) if name == group => {
                let question = format!("Remove the group {group}?");
                let detail = "Its members lose the access it gives. No files are deleted.";
                center::row(ui, &question, detail, |ui| {
                    if ui.add(Button::quiet(Icon::Back, "Cancel")).clicked() {
                        next = Some(Form::None);
                    }
                    if ui.add(Button::primary(Icon::Trash, "Remove")).clicked() {
                        *act = Some(Act::Change(Change::RemoveGroup(group.into())));
                    }
                });
            }
            _ => center::row(ui, group, "", |ui| {
                if ui.add(Button::icon(Icon::Trash, "Remove")).clicked() {
                    next = Some(Form::RemoveGroup(group.into()));
                }
                if ui.add(Button::icon(Icon::Edit, "Rename")).clicked() {
                    next = Some(Form::RenameGroup(group.into(), group.into()));
                }
            }),
        }
        if let Some(form) = next {
            self.form = form;
        }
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
fn secret_box(ui: &mut Ui, id: &str, label: &str, secret: &mut Secret) -> bool {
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
mod tests {
    use super::*;

    #[test]
    fn a_user_name_is_suggested_from_the_first_name() {
        assert_eq!(suggestion("Åsa Ek"), "asa");
        assert_eq!(suggestion("  O'Brien  "), "obrien");
        assert_eq!(suggestion(""), "");
    }

    #[test]
    fn the_removal_question_names_what_is_lost() {
        let account = Account {
            name: "ann".into(),
            home: "/home/ann".into(),
            ..Account::default()
        };
        assert!(loss(&account, false).contains("files stay in /home/ann"));
        assert!(loss(&account, true).contains("everything in /home/ann is deleted"));
    }
}
