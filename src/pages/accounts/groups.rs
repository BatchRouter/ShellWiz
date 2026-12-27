//! Groups and who is in them.

use super::*;

impl Accounts {
    pub(super) fn memberships(
        &mut self,
        ui: &mut Ui,
        status: &Status,
        account: &Account,
        act: &mut Option<Act>,
    ) {
        let open = self.groups_of == Some(account.uid);
        let pressed = center::more(ui, open, |ui| {
            if account.local {
                self.member_of(ui, status, account, act);
            }
        });
        if pressed {
            self.groups_of = (!open).then_some(account.uid);
            self.group_search.clear();
        }
    }

    fn member_of(
        &mut self,
        ui: &mut Ui,
        status: &Status,
        account: &Account,
        act: &mut Option<Act>,
    ) {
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

    pub(super) fn group_card(&mut self, ui: &mut Ui, status: &Status, act: &mut Option<Act>) {
        settings_card(ui, "Groups", None, |ui| {
            let pressed = center::more(ui, self.all_groups, |ui| {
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
            if pressed {
                self.all_groups = !self.all_groups;
            }
        });
    }

    fn group_row(&mut self, ui: &mut Ui, group: &str, act: &mut Option<Act>) {
        let mut next = None;
        let asked = matches!(&self.form, Form::RemoveGroup(name) if name == group);
        center::question(ui, ("group", group), asked, |ui| match &mut self.form {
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
        });
        if let Some(form) = next {
            self.form = form;
        }
    }
}
