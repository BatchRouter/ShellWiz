//! How ShellWiz runs on this desktop, and its settings page.
use crate::{Mode, model::Model, native::Host, panel_guard::Guard, session};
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
    main: bool,
    guard: Option<Guard>,
}

impl Controller {
    pub fn new(mode: Mode, _standalone: bool, isolated: bool, _overlay: bool) -> Self {
        let active = !isolated && mode.overlay();
        Self {
            status: if active {
                Status::Active
            } else {
                Status::Preview
            },
            // One taskbar looks after the panels of all displays. In live
            // mode, scripts/live.sh keeps them hidden across updates.
            main: active && mode == Mode::Current && !crate::has("--live"),
            guard: None,
        }
    }

    pub fn active(&self) -> bool {
        self.status == Status::Active
    }

    pub fn sync(&mut self, host: &Host, _replace: bool, _handoff: bool) {
        if !self.main || session::own() || !host.placed() {
            return;
        }
        let guard = match &mut self.guard {
            Some(guard) => guard,
            None => match Guard::start() {
                Ok(guard) => self.guard.insert(guard),
                Err(error) => {
                    crate::log(&format!("Keeping the desktop's own panel: {error}"));
                    self.main = false;
                    return;
                }
            },
        };
        if guard.gone() {
            self.guard = None;
            self.main = false;
        }
    }
}

pub fn settings(ui: &mut Ui, model: &mut Model) -> bool {
    settings_card(ui, "This desktop", None, |ui| {
        ui.label(match model.shell_mode {
            Status::Active if session::own() => {
                "ShellWiz is the desktop. Sign out to choose another one."
            }
            Status::Active => {
                "ShellWiz takes the place of your panel while it runs. Exit ShellWiz to get the panel back."
            }
            Status::Preview => "Preview only. Start ShellWiz without options to use the taskbar.",
        });
    });
    false
}
