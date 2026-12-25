//! Which speaker and which microphone the computer uses.

use eframe::egui::{self, RichText, Ui};
use wiz_ui::{Dropdown, fonts};

#[cfg_attr(target_os = "linux", path = "../linux/panels/devices.rs")]
mod native;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Speaker,
    Microphone,
}

impl Side {
    const BOTH: [Self; 2] = [Self::Speaker, Self::Microphone];

    fn name(self) -> &'static str {
        match self {
            Self::Speaker => "Speaker",
            Self::Microphone => "Microphone",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct List {
    /// The system's name of each device and the name people see.
    pub devices: Vec<(String, String)>,
    pub current: String,
}

/// Both sides, as the system has them now. Empty where it cannot be asked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Devices {
    pub lists: [List; 2],
}

#[derive(Default)]
pub(super) struct Choices {
    /// Asked for and not done yet, per side.
    wanted: [Option<String>; 2],
    /// Those the worker has not taken.
    queued: Vec<(Side, String)>,
    notice: Option<String>,
}

impl Choices {
    pub fn choose(&mut self, side: Side, name: String) {
        self.wanted[side as usize] = Some(name.clone());
        self.queued.retain(|(queued, _)| *queued != side);
        self.queued.push((side, name));
        self.notice = None;
    }

    pub fn take(&mut self) -> Vec<(Side, String)> {
        std::mem::take(&mut self.queued)
    }

    /// The system was read after `done`, so it now shows the truth. A newer
    /// choice keeps showing.
    pub fn answered(&mut self, done: &[(Side, Result<(), String>)]) {
        for (side, result) in done {
            if !self.queued.iter().any(|(queued, _)| queued == side) {
                self.wanted[*side as usize] = None;
            }
            if let Err(sentence) = result {
                self.notice = Some(sentence.clone());
            }
        }
    }

    fn shown<'a>(&'a self, side: Side, devices: &'a Devices) -> &'a str {
        self.wanted[side as usize]
            .as_deref()
            .unwrap_or(&devices.lists[side as usize].current)
    }
}

pub(super) fn read() -> Devices {
    native::read()
}

pub(super) fn set(side: Side, name: &str) -> Result<(), String> {
    native::set(side, name)
        .map_err(|()| format!("The {} could not be changed.", side.name().to_lowercase()))
}

/// The two lists. Returns what was chosen just now.
pub(super) fn show(ui: &mut Ui, devices: &Devices, choices: &Choices) -> Option<(Side, String)> {
    let mut chosen = None;
    let text = wiz_ui::palette(ui.ctx()).text;
    for side in Side::BOTH {
        let list = &devices.lists[side as usize];
        if list.devices.is_empty() {
            continue;
        }
        let shown = choices.shown(side, devices);
        let mut value = shown.to_owned();
        let options: Vec<(String, &str)> = list
            .devices
            .iter()
            .map(|(name, label)| (name.clone(), label.as_str()))
            .collect();
        ui.label(fonts::weight(ui.ctx(), side.name(), fonts::LABEL).color(text));
        let width = ui.available_width();
        ui.add(Dropdown::new(side.name(), &mut value, &options).width(width));
        if value != shown {
            chosen = Some((side, value));
        }
    }
    if let Some(notice) = &choices.notice {
        let color = ui.visuals().warn_fg_color;
        ui.label(RichText::new(notice).small().color(color));
    }
    if chosen.is_some() {
        ui.ctx().request_repaint_after(egui::Duration::ZERO);
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn devices() -> Devices {
        let list = |current: &str| List {
            devices: vec![(current.into(), current.into())],
            current: current.into(),
        };
        Devices {
            lists: [list("speakers"), list("mic")],
        }
    }

    #[test]
    fn a_choice_shows_at_once_and_the_system_has_the_last_word() {
        let (devices, mut choices) = (devices(), Choices::default());
        choices.choose(Side::Speaker, "headset".into());
        assert_eq!(choices.shown(Side::Speaker, &devices), "headset");
        assert_eq!(choices.shown(Side::Microphone, &devices), "mic");
        assert_eq!(choices.take(), [(Side::Speaker, "headset".to_owned())]);
        choices.answered(&[(
            Side::Speaker,
            Err("The speaker could not be changed.".into()),
        )]);
        assert_eq!(choices.shown(Side::Speaker, &devices), "speakers");
        assert!(choices.notice.is_some());
        choices.choose(Side::Speaker, "headset".into());
        assert_eq!(choices.notice, None);
    }

    #[test]
    fn a_newer_choice_outlives_the_answer_to_an_older_one() {
        let (devices, mut choices) = (devices(), Choices::default());
        choices.choose(Side::Speaker, "headset".into());
        choices.take();
        choices.choose(Side::Speaker, "screen".into());
        choices.answered(&[(Side::Speaker, Ok(()))]);
        assert_eq!(choices.shown(Side::Speaker, &devices), "screen");
    }
}
