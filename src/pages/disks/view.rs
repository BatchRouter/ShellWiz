//! The card of one drive.
use super::protect::{self, Why};
use super::types::{Block, Content, Disks, Kind, MOST_LETTERS, What};
use super::{Ask, Form, Press, types, words};
use crate::center;
use eframe::egui::{Id, Key, ProgressBar, RichText, Ui};
use wiz_ui::{Button, Icon, settings::settings_card};

pub enum Note<'a> {
    None,
    Doing(&'a str),
    Failed(&'a str),
}

pub struct Drive<'a> {
    pub disks: &'a Disks,
    pub drive: &'a types::Drive,
    pub busy: bool,
    pub note: Note<'a>,
    pub form: Option<&'a mut Form>,
    /// Whether the app for changing parts is installed.
    pub partitions: bool,
}

/// Whether a part has a line of its own.
fn listed(disks: &Disks, block: &Block) -> bool {
    if block.hidden && block.mounts.is_empty() {
        return false;
    }
    // A drive that is divided is shown by its parts.
    let divided = block.content == Content::Table;
    let divided_drive = block.part.is_none() && disks.above(&block.name).next().is_some();
    !(divided && (divided_drive || block.part.is_some()))
}

impl Drive<'_> {
    pub fn show(mut self, ui: &mut Ui) -> Option<Press> {
        let mut pressed = None;
        let protected = protect::protection(self.disks, &self.drive.id);
        let line = words::drive_line(self.drive);
        ui.push_id(&self.drive.id, |ui| {
            settings_card(ui, &self.drive.name, Some(&line), |ui| {
                self.head(ui, protected, &mut pressed);
                for (block, depth) in self.disks.parts(&self.drive.id) {
                    if listed(self.disks, block) {
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.add_space(depth as f32 * 18.);
                            ui.vertical(|ui| {
                                ui.push_id(&block.name, |ui| {
                                    self.part(ui, block, protected, &mut pressed);
                                });
                            });
                        });
                    }
                }
            });
        });
        pressed
    }

    fn head(&mut self, ui: &mut Ui, protected: Option<Why>, pressed: &mut Option<Press>) {
        if let Some(why) = protected {
            center::muted(ui, words::protected_line(why));
        }
        match self.note {
            Note::None => {}
            Note::Doing(text) => center::waiting(ui, text),
            Note::Failed(error) => center::warning(ui, error),
        }
        let health = self.drive.health.as_ref();
        if let Some(health) = health {
            if health.failing {
                center::warning(ui, &words::health_line(health));
            } else {
                center::muted(ui, &words::health_line(health));
            }
            if let Some(left) = health.testing {
                center::waiting(ui, &format!("Checking the drive, {left} % left"));
            }
        }
        let eject = words::can_eject(self.drive, protected);
        let check = health.is_some_and(|health| health.testing.is_none());
        let erase = words::can_erase_drive(self.drive, protected);
        let parts = protected.is_none() && self.drive.kind != Kind::Image;
        if parts && !self.partitions {
            center::muted(
                ui,
                "Parts can be changed with DiskWiz, which you can get in the store.",
            );
        }
        let parts = parts && self.partitions;
        if !eject && !check && !erase && !parts {
            return;
        }
        ui.add_enabled_ui(!self.busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                let label = match self.drive.kind {
                    Kind::Image => "Remove the image",
                    _ => "Eject",
                };
                if eject && ui.add(Button::secondary(Icon::Up, label)).clicked() {
                    *pressed = Some(Press::Do(What::Eject));
                }
                if check && ui.add(Button::secondary(Icon::Test, "Check now")).clicked() {
                    *pressed = Some(Press::Do(What::CheckHealth));
                }
                if erase
                    && ui
                        .add(Button::secondary(Icon::Trash, "Erase drive"))
                        .clicked()
                {
                    *pressed = Some(Press::Erase(None));
                }
                let label = "Change parts with DiskWiz";
                if parts && ui.add(Button::secondary(Icon::Open, label)).clicked() {
                    *pressed = Some(Press::Partitions);
                }
            });
        });
    }

    fn part(
        &mut self,
        ui: &mut Ui,
        block: &Block,
        protected: Option<Why>,
        pressed: &mut Option<Press>,
    ) {
        ui.label(wiz_ui::fonts::weight(
            ui.ctx(),
            words::part_name(block),
            600.,
        ));
        let muted = wiz_ui::palette(ui.ctx()).muted;
        ui.label(RichText::new(words::part_line(block)).small().color(muted));
        if let Some(used) = block.used {
            let width = ui.available_width().min(420.);
            let bar = ProgressBar::new(words::filled(used))
                .fill(wiz_ui::palette(ui.ctx()).accent)
                .desired_width(width)
                .desired_height(7.);
            ui.add(bar);
        }
        let can = words::can(block, self.drive.kind, protected);
        ui.add_enabled_ui(!self.busy, |ui| {
            ui.horizontal_wrapped(|ui| {
                let button = |ui: &mut Ui, shown: bool, icon, label| {
                    shown && ui.add(Button::secondary(icon, label)).clicked()
                };
                let name = || block.name.clone();
                if button(ui, can.open, Icon::Folder, "Open in Files") {
                    *pressed = block.mounts.first().cloned().map(Press::Open);
                }
                if button(ui, can.connect, Icon::Play, "Connect") {
                    *pressed = Some(Press::Do(What::Connect(name())));
                }
                if button(ui, can.disconnect, Icon::Stop, "Disconnect") {
                    *pressed = Some(Press::Do(What::Disconnect(name())));
                }
                if button(ui, can.unlock, Icon::Unlock, "Unlock") {
                    *pressed = Some(Press::Ask(name(), Ask::Unlock(Default::default())));
                }
                if button(ui, can.lock, Icon::Lock, "Lock") {
                    *pressed = Some(Press::Do(What::Lock(name())));
                }
                if button(ui, can.rename, Icon::Edit, "Change name") {
                    *pressed = Some(Press::Ask(name(), Ask::Rename(block.label.clone())));
                }
                if button(ui, can.erase, Icon::Trash, "Erase") {
                    *pressed = Some(Press::Erase(Some(name())));
                }
            });
            if can.at_start {
                let set = !block.starts.is_empty();
                let mut on = set;
                crate::desktop::switch_row(ui, "Connect when the computer starts", &mut on);
                if on != set {
                    let what = What::AtStart(block.name.clone(), on);
                    *pressed = Some(Press::Do(what));
                }
            }
            let form = self.form.as_mut().filter(|form| form.part == block.name);
            center::question(ui, ("ask", &block.name), form.is_some(), |ui| {
                if let Some(form) = form {
                    question(ui, block, &mut form.ask, pressed);
                }
            });
        });
    }
}

fn question(ui: &mut Ui, block: &Block, ask: &mut Ask, pressed: &mut Option<Press>) {
    let (label, ready, error) = match ask {
        Ask::Unlock(password) => ("Unlock", !password.text().is_empty(), None),
        Ask::Rename(name) => {
            let error = words::check_name(&block.fs, name.trim()).err();
            ("Save the name", error.is_none(), error)
        }
    };
    ui.label(match ask {
        Ask::Unlock(_) => "Password",
        Ask::Rename(_) => "New name",
    });
    let enter = match ask {
        Ask::Unlock(password) => {
            let output = wiz_ui::text_edit(ui, password.buffer())
                .id(Id::new("password").with(&block.name))
                .password(true)
                .char_limit(MOST_LETTERS)
                .desired_width(280.)
                .show(ui);
            // The undo history would keep copies.
            let mut state = output.state;
            state.clear_undoer();
            state.store(ui.ctx(), output.response.id);
            output.response
        }
        Ask::Rename(name) => {
            wiz_ui::text_edit(ui, name)
                .desired_width(280.)
                .show(ui)
                .response
        }
    };
    let enter = enter.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if let Some(error) = error {
        center::warning(ui, &error);
    }
    ui.horizontal(|ui| {
        let send = ui
            .add_enabled(ready, Button::primary(Icon::Check, label))
            .clicked();
        if send || (enter && ready) {
            *pressed = Some(Press::Send);
        }
        if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
            *pressed = Some(Press::Cancel);
        }
    });
}
