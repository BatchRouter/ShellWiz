//! Default speakers and microphone, above the mixer.
#[path = "../linux/pages/sound_devices.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::{self, Ui, vec2};
use native::{Device, More, State};
use std::ops::RangeInclusive;
use std::time::{Duration, Instant};
use wiz_ui::{Button, CONTROL_HEIGHT, Icon, motion, settings::settings_card};

const READ_INTERVAL: Duration = Duration::from_millis(1500);
const LABEL_WIDTH: f32 = 96.;

/// What a click asks for. Acted on after drawing.
enum Act {
    Speakers(String),
    Microphone(String),
    Mute(bool),
    Profile(String, String),
    Test(String),
    Amplify(bool),
}

/// The sliders that are sent while being dragged.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Knob {
    Microphone,
    Balance,
    Loudness,
}

#[derive(Default)]
pub struct SoundDevices {
    state: Option<State>,
    read: Job<Option<State>>,
    last_read: Option<Instant>,
    /// A change and the state read right after it.
    change: Job<(Result<(), String>, Option<State>)>,
    error: Option<String>,
    /// The slider being dragged, its value, and whether that still has to be sent.
    drag: Option<(Knob, i32, bool)>,
    more: bool,
}

impl SoundDevices {
    pub fn show(&mut self, ui: &mut Ui) {
        self.collect(ui);
        // Without sound the mixer below says why.
        let Some(state) = self.state.clone() else {
            return;
        };
        let mut act = None;
        settings_card(ui, "Devices", None, |ui| {
            if let Some(speaker) = picker(ui, "Speakers", &state.speakers, &state.speaker) {
                act = Some(Act::Speakers(speaker));
            }
            self.microphone(ui, &state, &mut act);
            self.more_options(ui, &state, &mut act);
            if let Some(error) = &self.error {
                center::warning(ui, error);
            }
        });
        if let Some(act) = act {
            self.act(ui, &state, act);
        }
        self.send_dragged(ui, &state);
    }

    fn collect(&mut self, ui: &mut Ui) {
        if let Some(state) = self.read.finished() {
            self.state = state;
        }
        if let Some((result, state)) = self.change.finished() {
            self.error = result.err();
            self.state = state;
            // Show the real level again, unless a newer one waits to be sent.
            self.drag = self.drag.filter(|(_, _, unsent)| *unsent);
        }
        if !self.read.busy()
            && !self.change.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            let more = self.more;
            self.read.start(ui, move || native::read(more));
        }
        ui.ctx().request_repaint_after(READ_INTERVAL);
    }

    fn microphone(&mut self, ui: &mut Ui, state: &State, act: &mut Option<Act>) {
        if state.microphones.is_empty() {
            center::muted(ui, "No microphone is connected.");
            return;
        }
        let devices: Vec<_> = state.microphones.iter().map(|m| m.device.clone()).collect();
        if let Some(name) = picker(ui, "Microphone", &devices, &state.microphone) {
            *act = Some(Act::Microphone(name));
        }
        let Some(microphone) = state.microphone() else {
            return;
        };
        ui.horizontal(|ui| {
            let label = field_label(ui, "Level");
            // Room for "100%" and "Unmute".
            let (percent, mute) = (42., 80.);
            let width = ui.available_width() - percent - mute - 2. * ui.spacing().item_spacing.x;
            let range = 0..=100;
            let level = self.slider(
                ui,
                Knob::Microphone,
                microphone.level.into(),
                range,
                width,
                label,
            );
            ui.add_sized(
                [percent, CONTROL_HEIGHT],
                egui::Label::new(format!("{level}%")),
            );
            let text = if microphone.muted { "Unmute" } else { "Mute" };
            let button = egui::Button::new(text).selected(microphone.muted);
            if ui.add_sized([mute, CONTROL_HEIGHT], button).clicked() {
                *act = Some(Act::Mute(!microphone.muted));
            }
        });
    }

    /// Shows the dragged value while there is one, and returns what is shown.
    fn slider(
        &mut self,
        ui: &mut Ui,
        knob: Knob,
        real: i32,
        range: RangeInclusive<i32>,
        width: f32,
        label: egui::Id,
    ) -> i32 {
        let mut value = match self.drag {
            Some((dragged, value, _)) if dragged == knob => value,
            _ => real,
        };
        ui.spacing_mut().slider_width = width.max(0.);
        let palette = wiz_ui::palette(ui.ctx());
        ui.visuals_mut().selection.bg_fill = palette.accent;
        // Without a filled part the rail must be seen on the card.
        if knob == Knob::Balance {
            ui.visuals_mut().widgets.inactive.bg_fill = palette.line;
        }
        let slider = egui::Slider::new(&mut value, range)
            .show_value(false)
            .trailing_fill(knob != Knob::Balance)
            .smart_aim(false);
        if ui.add(slider).labelled_by(label).changed() {
            self.drag = Some((knob, value, true));
        }
        value
    }

    fn more_options(&mut self, ui: &mut Ui, state: &State, act: &mut Option<Act>) {
        let button = center::more_button(ui, self.more);
        if button.clicked() {
            self.more = !self.more;
            // Read the extra choices at once.
            self.last_read = None;
        }
        let more = state.more.as_ref();
        motion::height(ui, button.id, self.more && more.is_some(), |ui| {
            let Some(more) = more else {
                return;
            };
            self.speakers(ui, more, act);
            for card in &more.cards {
                ui.push_id(&card.device.name, |ui| {
                    if more.cards.len() > 1 {
                        center::muted(ui, &card.device.label);
                    }
                    if let Some(profile) = picker(ui, "Profile", &card.profiles, &card.active) {
                        *act = Some(Act::Profile(card.device.name.clone(), profile));
                    }
                });
            }
        });
    }

    fn speakers(&mut self, ui: &mut Ui, more: &More, act: &mut Option<Act>) {
        let Some(output) = &more.output else {
            return;
        };
        if let Some(balance) = output.balance() {
            ui.horizontal(|ui| {
                let label = field_label(ui, "Balance");
                let width = ui.available_width() - 90. - ui.spacing().item_spacing.x;
                let shown = self.slider(ui, Knob::Balance, balance, -100..=100, width, label);
                ui.label(side_text(shown));
            });
        }
        let sounds: Vec<_> = output
            .channels
            .iter()
            .filter_map(|channel| Some((channel, native::test_sound(channel)?.0)))
            .collect();
        if !sounds.is_empty() {
            ui.horizontal_wrapped(|ui| {
                field_label(ui, "Test sound");
                for (channel, title) in sounds {
                    if ui.add(Button::secondary(Icon::Play, title)).clicked() {
                        *act = Some(Act::Test(channel.clone()));
                    }
                }
            });
        }
        let Some(amplify) = more.amplify else {
            return;
        };
        let mut on = amplify;
        crate::desktop::switch_row(ui, "Allow speaker volume above 100%", &mut on);
        if on != amplify {
            *act = Some(Act::Amplify(on));
        }
        if amplify {
            ui.horizontal(|ui| {
                let label = field_label(ui, "Volume");
                let width = ui.available_width() - 42. - ui.spacing().item_spacing.x;
                let range = 0..=native::LOUDEST as i32;
                let real = output.percent().min(native::LOUDEST) as i32;
                let shown = self.slider(ui, Knob::Loudness, real, range, width, label);
                ui.label(format!("{shown}%"));
            });
        }
    }

    fn start(&mut self, ui: &Ui, work: impl FnOnce() -> Result<(), String> + Send + 'static) {
        // A read that is still running may show the old state.
        self.read = Job::default();
        let more = self.more;
        self.change.start(ui, move || (work(), native::read(more)));
    }

    fn act(&mut self, ui: &Ui, state: &State, act: Act) {
        self.error = None;
        match act {
            Act::Speakers(name) => {
                self.drag = None;
                self.start(ui, move || native::set_speakers(&name));
            }
            Act::Microphone(name) => {
                self.drag = None;
                let old = state.microphone().cloned();
                self.start(ui, move || native::set_microphone(&name, old.as_ref()));
            }
            Act::Mute(muted) => {
                let name = state.microphone.clone();
                self.start(ui, move || native::set_mute(&name, muted));
            }
            Act::Profile(card, profile) => {
                self.drag = None;
                self.start(ui, move || native::set_profile(&card, &profile));
            }
            Act::Test(channel) => {
                let name = state.speaker.clone();
                self.start(ui, move || native::play_test(&name, &channel));
            }
            Act::Amplify(on) => {
                let name = state.speaker.clone();
                self.start(ui, move || native::set_amplify(on, &name));
            }
        }
    }

    /// One change at a time, so values arrive in the order they were dragged.
    fn send_dragged(&mut self, ui: &Ui, state: &State) {
        if self.change.busy() {
            return;
        }
        let Some((knob, value, true)) = self.drag else {
            return;
        };
        self.drag = Some((knob, value, false));
        self.error = None;
        let speaker = state.speaker.clone();
        let microphone = state.microphone.clone();
        self.start(ui, move || match knob {
            Knob::Microphone => native::set_level(&microphone, value.clamp(0, 100) as u8),
            Knob::Balance => native::set_balance(&speaker, value),
            Knob::Loudness => native::set_output_level(&speaker, value.max(0) as u32),
        });
    }
}

fn side_text(balance: i32) -> String {
    match balance {
        0 => "Center".into(),
        ..0 => format!("Left {}%", -balance),
        _ => format!("Right {balance}%"),
    }
}

/// A label of one width, so the controls line up.
fn field_label(ui: &mut Ui, text: &str) -> egui::Id {
    ui.allocate_ui_with_layout(
        vec2(LABEL_WIDTH, CONTROL_HEIGHT),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_width(LABEL_WIDTH);
            ui.label(text).id
        },
    )
    .inner
}

/// The newly chosen device's name.
fn picker(ui: &mut Ui, label: &str, devices: &[Device], current: &str) -> Option<String> {
    let mut chosen = None;
    ui.horizontal(|ui| {
        let id = field_label(ui, label);
        let selected = devices
            .iter()
            .find(|device| device.name == current)
            .map_or("Choose one", |device| &device.label);
        egui::ComboBox::from_id_salt(("sound_device", label))
            .width(ui.available_width())
            .truncate()
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for device in devices {
                    let is_current = device.name == current;
                    if ui.selectable_label(is_current, &device.label).clicked() && !is_current {
                        chosen = Some(device.name.clone());
                    }
                }
            })
            .response
            .labelled_by(id);
    });
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn balance_is_said_as_a_side() {
        assert_eq!(side_text(0), "Center");
        assert_eq!(side_text(-30), "Left 30%");
        assert_eq!(side_text(5), "Right 5%");
    }
}
