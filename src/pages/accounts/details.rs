//! Changing one account: name, picture, type, password and removal.

use super::*;
use eframe::egui::{Image, vec2};

impl Accounts {
    pub(super) fn own(
        &mut self,
        ui: &mut Ui,
        status: &Status,
        account: &Account,
        act: &mut Option<Act>,
    ) {
        settings_card(ui, "Your account", None, |ui| {
            self.heading(ui, status, account, |_| {});
            self.name(ui, account, act);
            self.picture(ui, account, act);
            let asked = matches!(self.form, Form::Password { .. });
            center::question(ui, "password", asked, |ui| {
                if asked {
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
            });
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

    pub(super) fn others(&mut self, ui: &mut Ui, status: &Status, me: u32, act: &mut Option<Act>) {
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
        let asked = matches!(self.form, Form::Reset { uid, .. } if uid == account.uid);
        center::question(ui, "new password", asked, |ui| {
            if asked {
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
        });
        self.memberships(ui, status, account, act);
        self.removal(ui, status, me, account, act);
    }

    pub(super) fn name(&mut self, ui: &mut Ui, account: &Account, act: &mut Option<Act>) {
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
        let asked = matches!(self.form, Form::Demote(uid) if uid == account.uid);
        center::question(ui, "demote", asked, |ui| {
            if !asked {
                return;
            }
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
        });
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
        let asked = matches!(self.form, Form::Remove { .. });
        center::question(ui, "remove", asked, |ui| {
            if asked {
                self.ask_removal(ui, account, act);
            } else if ui
                .add(Button::secondary(Icon::Trash, "Remove account"))
                .clicked()
            {
                self.form = Form::Remove {
                    uid: account.uid,
                    files: false,
                };
            }
        });
    }

    fn ask_removal(&mut self, ui: &mut Ui, account: &Account, act: &mut Option<Act>) {
        let Form::Remove { uid, files } = &mut self.form else {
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
}
