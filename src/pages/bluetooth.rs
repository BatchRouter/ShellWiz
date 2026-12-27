//! Bluetooth: the adapter, paired devices and pairing.
#[cfg_attr(target_os = "linux", path = "../linux/pages/bluetooth.rs")]
#[cfg_attr(windows, path = "../windows/pages/bluetooth.rs")]
mod native;

use crate::center::{self, Job};
use eframe::egui::{self, RichText, Ui};
use native::{Device, Pairing, Prompt, Search, State};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "bluetooth",
    title: "Bluetooth",
    words: "wireless headphones headset mouse keyboard phone pair connect device battery manager",
    rows: if native::HAS_COMPUTER {
        &["Use Bluetooth", "Visible to other devices"]
    } else {
        &["Use Bluetooth"]
    },
    show: |ui, shown| shown.state::<Bluetooth>().show(ui),
};

const READ_INTERVAL: Duration = Duration::from_millis(2500);
/// Choices for how long the computer stays visible, in seconds.
const VISIBLE_FOR: [u32; 4] = [120, 600, 1800, 0];
const LONGEST_NAME: usize = 64;

#[derive(Default)]
pub struct Bluetooth {
    state: Option<Result<State, String>>,
    read: Job<Result<State, String>>,
    last_read: Option<Instant>,
    change: Job<Result<(), String>>,
    error: Option<String>,
    search: Option<Search>,
    /// Keeps the found devices listed after the search ends.
    searched: bool,
    /// The pairing and the device's name.
    pairing: Option<(Pairing, String)>,
    /// The code being typed for a device that has its own.
    code: String,
    /// The device whose removal waits for a second click.
    removing: Option<String>,
    more: bool,
    /// The computer's name while it is being changed.
    name: Option<String>,
}

/// What a click asks for. Acted on after drawing.
enum Act {
    Power(bool),
    Connect(String),
    Disconnect(String),
    OpenElsewhere,
    Remove(String),
    Find,
    StopFinding,
    Pair(Device),
    Answer(u64, Option<String>),
    CancelPairing,
    Visible(bool),
    VisibleFor(u32),
    Name(String),
}

impl Bluetooth {
    pub fn show(&mut self, ui: &mut Ui) {
        self.collect(ui);
        let state = match &self.state {
            Some(Ok(state)) => state.clone(),
            Some(Err(error)) => return center::caution(ui, error),
            None => return center::waiting(ui, "Looking for Bluetooth"),
        };
        if self.change.busy() {
            center::waiting(ui, "Waiting for the device");
        } else if let Some(error) = &self.error {
            center::failed(ui, error);
        }
        let mut act = None;
        center::question(ui, "pairing", self.pairing.is_some(), |ui| {
            if let Some((pairing, name)) = &self.pairing {
                question(ui, pairing.prompt(), name, &mut self.code, &mut act);
            }
        });
        self.power(ui, &state, &mut act);
        if state.adapter.powered {
            ui.add_enabled_ui(!self.change.busy() && self.pairing.is_none(), |ui| {
                self.paired(ui, &state, &mut act);
                self.found(ui, &state, &mut act);
                self.more_options(ui, &state, &mut act);
            });
        }
        if let Some(act) = act {
            self.act(ui, &state, act);
        }
    }

    /// Takes in what finished and reads again when it is time.
    fn collect(&mut self, ui: &mut Ui) {
        if let Some(state) = self.read.finished() {
            self.state = Some(state);
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.reread();
        }
        if let Some(search) = &self.search {
            search.keep();
            if let Some(result) = search.finished() {
                self.search = None;
                if let Err(error) = result {
                    self.error = Some(error);
                }
                self.reread();
            }
        }
        if let Some((pairing, _)) = &self.pairing
            && let Some(result) = pairing.finished()
        {
            self.pairing = None;
            self.error = result.err();
            self.reread();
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

    /// A read that is still running may show the state from before a change.
    fn reread(&mut self) {
        self.read = Job::default();
        self.last_read = None;
    }

    fn power(&self, ui: &mut Ui, state: &State, act: &mut Option<Act>) {
        settings_card(ui, "Bluetooth", None, |ui| {
            let adapter = &state.adapter;
            let mut on = adapter.powered;
            ui.add_enabled_ui(adapter.block.is_none() && !self.change.busy(), |ui| {
                crate::desktop::switch_row(ui, "Use Bluetooth", &mut on);
            });
            if on != adapter.powered {
                *act = Some(Act::Power(on));
            }
            if let Some(block) = adapter.block {
                center::muted(ui, native::block_text(block));
            }
        });
    }

    fn paired(&mut self, ui: &mut Ui, state: &State, act: &mut Option<Act>) {
        settings_card(ui, "Your devices", None, |ui| {
            let mut none = true;
            for device in state.devices.iter().filter(|d| d.paired || d.connected) {
                none = false;
                ui.push_id(&device.path, |ui| {
                    let asked = self.removing.as_ref() == Some(&device.path);
                    center::question(ui, "remove", asked, |ui| {
                        if asked {
                            self.confirm_remove(ui, device, act);
                        } else {
                            self.device(ui, device, act);
                        }
                    });
                });
            }
            if none {
                center::muted(ui, "No paired devices yet.");
            }
            if !native::CONNECTS {
                center::muted(ui, "Devices are connected in Windows Settings.");
                let button = Button::secondary(Icon::Open, "Open Bluetooth settings");
                if ui.add(button).clicked() {
                    *act = Some(Act::OpenElsewhere);
                }
            }
        });
    }

    fn device(&mut self, ui: &mut Ui, device: &Device, act: &mut Option<Act>) {
        center::row(ui, &device.name, &detail(device), |ui| {
            if ui
                .add(Button::icon(Icon::Trash, "Remove"))
                .on_hover_text("Remove")
                .clicked()
            {
                self.removing = Some(device.path.clone());
            }
            if !native::CONNECTS {
            } else if device.connected {
                if ui
                    .add(Button::secondary(Icon::Close, "Disconnect"))
                    .clicked()
                {
                    *act = Some(Act::Disconnect(device.path.clone()));
                }
            } else if ui.add(Button::secondary(Icon::Link, "Connect")).clicked() {
                *act = Some(Act::Connect(device.path.clone()));
            }
        });
    }

    fn confirm_remove(&mut self, ui: &mut Ui, device: &Device, act: &mut Option<Act>) {
        center::warning(
            ui,
            &format!(
                "Remove {}? The pairing is forgotten, and you must pair it again to use it.",
                device.name
            ),
        );
        ui.horizontal(|ui| {
            if ui.add(Button::primary(Icon::Trash, "Remove")).clicked() {
                *act = Some(Act::Remove(device.path.clone()));
                self.removing = None;
            }
            if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                self.removing = None;
            }
        });
    }

    fn found(&self, ui: &mut Ui, state: &State, act: &mut Option<Act>) {
        settings_card(ui, "Add a device", None, |ui| {
            if self.search.is_some() {
                ui.horizontal(|ui| {
                    if ui.add(Button::secondary(Icon::Stop, "Stop")).clicked() {
                        *act = Some(Act::StopFinding);
                    }
                    center::waiting(ui, "Searching. Put your device in pairing mode.");
                });
            } else if ui
                .add(Button::primary(Icon::Search, "Find devices"))
                .clicked()
            {
                *act = Some(Act::Find);
            }
            if !self.searched {
                return;
            }
            let mut none = true;
            for device in state
                .devices
                .iter()
                .filter(|d| d.named && !d.paired && !d.connected)
            {
                none = false;
                ui.push_id(&device.path, |ui| {
                    center::row(ui, &device.name, device.kind, |ui| {
                        if ui.add(Button::secondary(Icon::Add, "Pair")).clicked() {
                            *act = Some(Act::Pair(device.clone()));
                        }
                    });
                });
            }
            if none && self.search.is_none() {
                center::muted(ui, "No new devices were found.");
            }
        });
    }

    fn more_options(&mut self, ui: &mut Ui, state: &State, act: &mut Option<Act>) {
        if !native::HAS_COMPUTER {
            return;
        }
        let pressed = center::more(ui, self.more, |ui| self.this_computer(ui, state, act));
        if pressed {
            self.more = !self.more;
            self.name = None;
        }
    }

    fn this_computer(&mut self, ui: &mut Ui, state: &State, act: &mut Option<Act>) {
        let adapter = &state.adapter;
        settings_card(ui, "This computer", None, |ui| {
            let mut visible = adapter.visible;
            crate::desktop::switch_row(ui, "Visible to other devices", &mut visible);
            if visible != adapter.visible {
                *act = Some(Act::Visible(visible));
            }
            ui.horizontal(|ui| {
                let label = ui.label("Stay visible for").id;
                egui::ComboBox::from_id_salt("bluetooth_visible_for")
                    .selected_text(duration(adapter.visible_for))
                    .show_ui(ui, |ui| {
                        for seconds in VISIBLE_FOR {
                            let current = seconds == adapter.visible_for;
                            if ui.selectable_label(current, duration(seconds)).clicked() && !current
                            {
                                *act = Some(Act::VisibleFor(seconds));
                            }
                        }
                    })
                    .response
                    .labelled_by(label);
            });
            let label = ui.label("Name that other devices see").id;
            ui.horizontal(|ui| {
                let mut name = self.name.clone().unwrap_or_else(|| adapter.name.clone());
                let field = wiz_ui::text_edit(ui, &mut name)
                    .char_limit(LONGEST_NAME)
                    .desired_width(280.)
                    .show(ui);
                if field.response.response.labelled_by(label).changed() {
                    self.name = Some(name.clone());
                }
                if ui
                    .add_enabled(
                        name != adapter.name,
                        Button::secondary(Icon::Check, "Save name"),
                    )
                    .clicked()
                {
                    self.name = None;
                    *act = Some(Act::Name(name));
                }
            });
        });
    }

    fn act(&mut self, ui: &Ui, state: &State, act: Act) {
        let adapter = state.adapter.path.clone();
        let ctx = ui.ctx().clone();
        let viewport = ctx.viewport_id();
        let wake = move || ctx.request_repaint_of(viewport);
        match act {
            Act::Power(on) => {
                if !on {
                    self.search = None;
                    self.searched = false;
                }
                self.change
                    .start(ui, move || native::set_power(&adapter, on));
            }
            Act::OpenElsewhere => self.change.start(ui, native::open_page),
            Act::Connect(device) => self.change.start(ui, move || native::connect(&device)),
            Act::Disconnect(device) => self.change.start(ui, move || native::disconnect(&device)),
            Act::Remove(device) => self
                .change
                .start(ui, move || native::remove(&adapter, &device)),
            Act::Find => {
                self.error = None;
                self.searched = true;
                self.search = Some(Search::start(adapter, wake));
            }
            Act::StopFinding => self.search = None,
            Act::Pair(device) => {
                // Pairing works best while the radio is not searching.
                self.search = None;
                self.error = None;
                self.code.clear();
                let known = state
                    .devices
                    .iter()
                    .filter(|d| d.paired)
                    .map(|d| d.path.clone())
                    .collect();
                self.pairing = Some((Pairing::start(device.path, known, wake), device.name));
            }
            Act::Answer(question, answer) => {
                if let Some((pairing, _)) = &self.pairing {
                    pairing.answer(question, answer);
                }
                self.code.clear();
            }
            Act::CancelPairing => self.pairing = None,
            Act::Visible(on) => self
                .change
                .start(ui, move || native::set_visible(&adapter, on)),
            Act::VisibleFor(seconds) => self
                .change
                .start(ui, move || native::set_visible_for(&adapter, seconds)),
            Act::Name(name) => self
                .change
                .start(ui, move || native::set_name(&adapter, &name)),
        }
    }
}

/// The pairing dialogue, above everything else so it is seen.
fn question(
    ui: &mut Ui,
    prompt: Option<Prompt>,
    name: &str,
    code: &mut String,
    act: &mut Option<Act>,
) {
    settings_card(ui, &format!("Pairing with {name}"), None, |ui| {
        let big = |ui: &mut Ui, text: &str| {
            ui.label(RichText::new(text).size(28.).strong());
        };
        match prompt {
            None => center::waiting(ui, "Talking to the device"),
            Some(Prompt::Confirm { question, number }) => {
                ui.label("Does the device show the same number?");
                big(ui, &number);
                ui.horizontal(|ui| {
                    if ui.add(Button::primary(Icon::Check, "Pair")).clicked() {
                        *act = Some(Act::Answer(question, Some(String::new())));
                    }
                    if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                        *act = Some(Act::Answer(question, None));
                    }
                });
                return;
            }
            Some(Prompt::Enter { question, digits }) => {
                ui.label("Type the code of the device. Its manual has it, often 0000 or 1234.");
                wiz_ui::text_edit(ui, code)
                    .char_limit(if digits { 6 } else { 16 })
                    .desired_width(160.)
                    .show(ui);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!code.is_empty(), Button::primary(Icon::Check, "Pair"))
                        .clicked()
                    {
                        *act = Some(Act::Answer(question, Some(code.clone())));
                    }
                    if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                        *act = Some(Act::Answer(question, None));
                    }
                });
                return;
            }
            Some(Prompt::Show { code }) => {
                ui.label("Type this code on the device, then press Enter.");
                big(ui, &code);
            }
        }
        if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
            *act = Some(Act::CancelPairing);
        }
    });
}

fn duration(seconds: u32) -> String {
    match seconds {
        0 => "Until turned off".into(),
        60 => "1 minute".into(),
        _ if seconds.is_multiple_of(60) => format!("{} minutes", seconds / 60),
        _ => format!("{seconds} seconds"),
    }
}

/// The line under a device's name.
fn detail(device: &Device) -> String {
    let connected = if device.connected {
        "Connected"
    } else {
        "Not connected"
    };
    let mut detail = format!("{} · {connected}", device.kind);
    if let Some(percent) = device.battery
        && device.connected
    {
        detail.push_str(&format!(" · Battery {percent}%"));
    }
    detail
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_line_says_its_kind_state_and_battery() {
        let mut device = Device {
            path: String::new(),
            name: "x".into(),
            named: true,
            kind: "Headset",
            paired: true,
            connected: true,
            battery: Some(80),
        };
        assert_eq!(detail(&device), "Headset · Connected · Battery 80%");
        device.connected = false;
        assert_eq!(detail(&device), "Headset · Not connected");
    }

    #[test]
    fn visibility_times_are_said_in_minutes() {
        assert_eq!(duration(0), "Until turned off");
        assert_eq!(duration(180), "3 minutes");
        assert_eq!(duration(90), "90 seconds");
    }
}
