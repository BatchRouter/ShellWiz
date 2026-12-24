//! How ShellWiz runs on this desktop, and its settings page.
use crate::{Mode, model::Model, native::Host};
use eframe::egui::Ui;
use wiz_ui::settings::settings_card;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Status {
    #[default]
    Preview,
    Active,
}

pub struct Controller {
    pub status: Status,
}

impl Controller {
    pub fn new(mode: Mode, _standalone: bool, isolated: bool, _overlay: bool) -> Self {
        Self {
            status: if !isolated && mode.overlay() {
                Status::Active
            } else {
                Status::Preview
            },
        }
    }

    pub fn active(&self) -> bool {
        self.status == Status::Active
    }

    pub fn sync(&mut self, _host: &Host, _replace: bool, _handoff: bool) {}
}

pub fn settings(ui: &mut Ui, model: &mut Model) -> bool {
    settings_card(ui, "This desktop", None, |ui| {
        ui.label(match model.shell_mode {
            Status::Active => "ShellWiz runs next to your current desktop. Exit it to go back.",
            Status::Preview => "Preview only. Start ShellWiz without options to use the taskbar.",
        });
    });
    false
}
