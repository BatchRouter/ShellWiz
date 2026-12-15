//! Taskbar ownership on an existing desktop is a temporary lease. Changing
//! the Windows sign-in shell is a separate choice made in Windows policy.
use crate::{Mode, desktop::switch_row, model::Model, native::Host, tray_guard::Guard};
use eframe::egui::Ui;
use shellwiz::signin::{self, PolicyState};
use wiz_ui::settings::settings_card;

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Status {
    #[default]
    Preview,
    Separate,
    Standalone,
    Compatibility,
    Overlay,
    Waiting,
    Active,
    Tray,
    Unavailable,
}

impl Status {
    fn initial(mode: Mode, standalone: bool, isolated: bool, overlay: bool) -> Self {
        match mode {
            _ if isolated => Self::Preview,
            Mode::Shell | Mode::Secondary if standalone => Self::Standalone,
            Mode::Shell => Self::Separate,
            Mode::Current | Mode::Secondary if overlay => Self::Compatibility,
            Mode::Current | Mode::Secondary => Self::Waiting,
            _ => Self::Preview,
        }
    }

    fn manageable(self) -> bool {
        matches!(
            self,
            Self::Waiting | Self::Active | Self::Tray | Self::Overlay | Self::Unavailable
        )
    }

    fn description(self) -> &'static str {
        match self {
            Self::Active => {
                "ShellWiz owns this taskbar. Explorer is still running for your apps, tray and notifications."
            }
            Self::Waiting => {
                "Waiting for a Windows taskbar on this display. ShellWiz will take over when it is ready."
            }
            Self::Overlay => "Both taskbars are running. ShellWiz sits above the Windows bar.",
            Self::Tray => "Windows has the tray until you move away.",
            Self::Compatibility => {
                "Compatibility mode keeps both taskbars. Restart without --overlay to use replacement mode."
            }
            Self::Unavailable => {
                "The taskbar guard is unavailable. Switch replacement off and on to retry."
            }
            Self::Standalone => {
                "ShellWiz is the desktop shell. Press Ctrl+Alt+F11 to return to Explorer for this session."
            }
            Self::Separate => {
                "This is a separate desktop. Ctrl+Alt+F11 returns to your original desktop."
            }
            Self::Preview => {
                "Preview only. Open ShellWiz on your desktop to replace the Windows taskbar."
            }
        }
    }
}

pub struct Controller {
    pub status: Status,
    guard: Option<Guard>,
}

impl Controller {
    pub fn new(mode: Mode, standalone: bool, isolated: bool, overlay: bool) -> Self {
        Self {
            status: Status::initial(mode, standalone, isolated, overlay),
            guard: None,
        }
    }

    pub fn active(&self) -> bool {
        self.status == Status::Active
    }

    pub fn sync(&mut self, host: &Host, replace: bool, handoff: bool) {
        if !self.status.manageable() {
            return;
        }
        if !replace {
            self.guard = None;
            self.status = Status::Overlay;
            return;
        }
        if self.status == Status::Unavailable {
            return;
        }
        let placed = host.placed();
        if self.guard.is_none() && placed && !handoff {
            match Guard::start(host.handle) {
                Ok(guard) => self.guard = Some(guard),
                Err(error) => {
                    self.fail(error);
                    return;
                }
            }
        }
        if let Some(guard) = &mut self.guard {
            if let Err(error) = guard.update(placed && !handoff) {
                self.fail(error);
                return;
            }
            self.status = if handoff {
                Status::Tray
            } else if placed && guard.owns_tray() {
                Status::Active
            } else {
                Status::Waiting
            };
        }
    }

    fn fail(&mut self, error: String) {
        shellwiz::log(&format!("Keeping Explorer's taskbar available: {error}"));
        self.guard = None;
        self.status = Status::Unavailable;
    }
}

/// Returns true only for the explicit request to preview an isolated desktop.
pub fn settings(ui: &mut Ui, model: &mut Model) -> bool {
    let mode = model.shell_mode;
    settings_card(ui, "This desktop", None, |ui| {
        if mode.manageable() {
            switch_row(
                ui,
                "Replace Windows taskbar",
                &mut model.appearance.replace_taskbar,
            );
        }
        ui.label(mode.description());
        if mode.manageable() {
            ui.weak(
                "Choose Windows tray for temporary access or Exit ShellWiz to restore Windows.",
            );
        }
    });
    settings_card(
        ui,
        "Start ShellWiz at sign-in",
        Some(
            "Run ShellWiz instead of Explorer for one account. Windows tray apps and native notifications may be unavailable.",
        ),
        |ui| {
            if mode == Status::Preview || mode == Status::Separate {
                ui.weak("Check the installed copy and sign-in policy from the main desktop.");
                return;
            }
            if ui.button("Refresh status").clicked() {
                model.signin = None;
            }
            let state = model.signin.get_or_insert_with(signin::status);
            match &state.policy {
                Ok(PolicyState::Unset) => ui.label("No custom interface policy is applied."),
                Ok(PolicyState::ShellWiz) => {
                    ui.label("Windows has applied the ShellWiz sign-in policy.")
                }
                Ok(PolicyState::Other) => ui.label(
                    "A different custom interface is configured. Leave that policy in place.",
                ),
                Err(reason) => ui.label(reason),
            };
            if let Err(reason) = &state.install {
                ui.weak(reason);
            }
            if let Some(path) = state.policy_command()
                && ui.button("Copy installed path").clicked()
            {
                ui.ctx().copy_text(path);
            }
            if matches!(state.policy, Ok(PolicyState::Unset | PolicyState::ShellWiz)) {
                ui.collapsing("Set up a test account", |ui| {
                    ui.label("Install and check ShellWiz in that account first. Keep another administrator account available.");
                    ui.label(signin::POLICY_STEPS);
                    ui.label("Refresh status before signing out. Setup never changes sign-in policy.");
                });
            }
        },
    );
    settings_card(ui, "Recovery after a custom sign-in", None, |ui| {
        ui.label(signin::RECOVERY_NOW);
        ui.weak(signin::RECOVERY_POLICY);
    });
    let mut preview = false;
    if model.shared {
        settings_card(
            ui,
            "Separate desktop test",
            Some("Open a temporary workspace. Your current apps stay on this desktop."),
            |ui| {
                preview = ui.button("Preview separate desktop…").clicked();
            },
        );
    }
    preview
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_current_desktop_bars_can_take_a_lease() {
        for mode in [Mode::Current, Mode::Secondary] {
            assert!(Status::initial(mode, false, false, false).manageable());
            assert!(!Status::initial(mode, false, true, false).manageable());
            assert!(!Status::initial(mode, false, false, true).manageable());
        }
        for mode in [Mode::Shell, Mode::Secondary] {
            assert_eq!(
                Status::initial(mode, true, false, false),
                Status::Standalone
            );
        }
        for mode in [
            Mode::Shell,
            Mode::Preview,
            Mode::Bar,
            Mode::Keys,
            Mode::Backdrop(1, 2),
        ] {
            assert!(!Status::initial(mode, false, false, false).manageable());
        }
    }

    #[test]
    fn old_preferences_enable_replacement_without_changing_user_choices() {
        let saved: crate::model::Appearance = serde_json::from_str(r#"{"left":true}"#).unwrap();
        assert!(saved.replace_taskbar && saved.left);
        let saved: crate::model::Appearance =
            serde_json::from_str(r#"{"replace_taskbar":false}"#).unwrap();
        assert!(!saved.replace_taskbar);
    }
}
