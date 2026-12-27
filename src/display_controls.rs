#[cfg_attr(target_os = "linux", path = "linux/display.rs")]
mod native;
mod preview;

use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use eframe::egui::{RichText, Ui};
use shellwiz::OS;
use wiz_ui::{Button, Dropdown, Icon, palette, settings::settings_card};

use self::native::Screen;
use self::preview::{Decision, Preview, Update};

const POLL_INTERVAL: Duration = Duration::from_secs(1);

pub(crate) fn display_number(device: &str) -> Option<u32> {
    device.strip_prefix(r"\\.\DISPLAY")?.parse().ok()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Resolution {
    width: u32,
    height: u32,
}

impl Resolution {
    fn label(self) -> String {
        format!("{} × {}", self.width, self.height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Mode {
    resolution: Resolution,
    hz: u32,
}

impl Mode {
    fn refresh_label(self) -> String {
        if self.hz > 1 {
            format!("{} Hz", self.hz)
        } else {
            "Driver default".into()
        }
    }

    fn label(self) -> String {
        format!("{} at {}", self.resolution.label(), self.refresh_label())
    }
}

#[derive(Default)]
pub struct DisplayControls {
    desktop: Vec<Screen>,
    initialized: bool,
    selection: Option<usize>,
    modes: Vec<Mode>,
    draft: Option<Mode>,
    next_poll: Option<Instant>,
    read_error: Option<String>,
    status: Option<Result<&'static str, String>>,
    preview: Option<Preview>,
}

impl DisplayControls {
    pub fn show(&mut self, ui: &mut Ui) {
        self.poll_preview();
        if self.preview.is_none() && self.next_poll.is_none_or(|next| Instant::now() >= next) {
            self.refresh();
        }

        settings_card(ui, "Display mode", None, |ui| {
            if self.preview.is_some() {
                ui.push_id("active_preview", |ui| self.show_preview(ui));
            } else if let Some(error) = &self.read_error {
                show_error(ui, error);
            } else {
                self.show_editor(ui);
            }
            if let Some(result) = &self.status {
                match result {
                    Ok(message) => {
                        ui.label(RichText::new(*message).color(palette(ui.ctx()).muted));
                    }
                    Err(error) => show_error(ui, error),
                }
            }
            #[cfg(target_os = "linux")]
            if self.read_error.is_none() {
                let text = "A kept mode lasts until you sign out.";
                ui.label(RichText::new(text).small().color(palette(ui.ctx()).muted));
            }
        });
        ui.ctx().request_repaint_after(POLL_INTERVAL);
    }

    fn refresh(&mut self) {
        self.next_poll = Some(Instant::now() + POLL_INTERVAL);
        match native::snapshot() {
            Ok(desktop) => {
                self.read_error = None;
                if !self.initialized || desktop != self.desktop {
                    let selection = if self.initialized {
                        self.selection.and_then(|index| {
                            let old = &self.desktop[index];
                            desktop.iter().position(|screen| {
                                screen.device == old.device && screen.target() == old.target()
                            })
                        })
                    } else {
                        desktop
                            .iter()
                            .position(|screen| screen.primary)
                            .or_else(|| (!desktop.is_empty()).then_some(0))
                    };
                    let had_pending = self.draft.is_some_and(|draft| {
                        self.selection
                            .is_some_and(|index| self.desktop[index].active().mode != draft)
                    });
                    self.desktop = desktop;
                    self.initialized |= !self.desktop.is_empty();
                    self.select(selection);
                    if had_pending && self.status.is_none() {
                        self.status = Some(Err(
                            "The display settings changed. Review the current mode.".into(),
                        ));
                    }
                }
            }
            Err(error) => self.read_error = Some(error),
        }
    }

    fn select(&mut self, selection: Option<usize>) {
        self.selection = selection;
        let screen = self.selected();
        self.draft = screen.map(|screen| screen.active().mode);
        self.modes = self
            .selected()
            .and_then(|screen| {
                screen
                    .target()
                    .map(|target| native::supported_modes(&target, screen.active()))
            })
            .unwrap_or_default();
    }

    fn selected(&self) -> Option<&Screen> {
        self.selection.and_then(|index| self.desktop.get(index))
    }

    fn show_editor(&mut self, ui: &mut Ui) {
        if self.desktop.is_empty() {
            ui.label(format!("{OS} did not report an active display."));
            return;
        }
        let mut selection = self.selection;
        ui.label("Display");
        let labels: Vec<String> = self.desktop.iter().map(Screen::label).collect();
        let screens = labels.iter().enumerate();
        let mut options: Vec<_> = screens
            .map(|(index, label)| (Some(index), label.as_str()))
            .collect();
        if self.selected().is_none() {
            options.push((selection, "Choose a display"));
        }
        let width = ui.available_width().min(340.0);
        ui.add(Dropdown::new("Display", &mut selection, &options).width(width));
        if selection != self.selection {
            self.status = None;
            self.select(selection);
        }

        let Some(screen) = self.selected() else {
            return;
        };
        let active = screen.active().mode;
        ui.label(
            RichText::new(format!("Current mode  {}", active.label()))
                .color(palette(ui.ctx()).muted),
        );
        let Some(target) = screen.target() else {
            ui.label(format!(
                "{OS} does not report a unique monitor for this display. Mode changes are unavailable."
            ));
            return;
        };
        if self.modes.is_empty() {
            ui.label(format!("{OS} did not report compatible display modes."));
            return;
        }

        let mut mode = self.draft.unwrap_or(active);
        self.show_mode(ui, active, &mut mode);
        if self.draft != Some(mode) {
            self.status = None;
        }
        self.draft = Some(mode);

        let can_preview = mode != active && self.modes.binary_search(&mode).is_ok();
        if ui
            .add_enabled(can_preview, Button::primary(Icon::Check, "Preview mode"))
            .clicked()
        {
            self.status = None;
            match Preview::start(self.desktop.clone(), target, mode, ui.ctx().clone()) {
                Ok(preview) => self.preview = Some(preview),
                Err(error) => self.status = Some(Err(error)),
            }
        }
    }

    fn show_mode(&self, ui: &mut Ui, active: Mode, mode: &mut Mode) {
        let mut resolutions = self
            .modes
            .iter()
            .map(|mode| mode.resolution)
            .collect::<Vec<_>>();
        // A dropdown shows nothing for a value that is not in its list.
        resolutions.extend([active.resolution, mode.resolution]);
        resolutions.sort_unstable();
        resolutions.dedup();

        let old_mode = *mode;
        let name = ui.label("Resolution");
        let labels: Vec<_> = resolutions
            .into_iter()
            .rev()
            .map(|resolution| (resolution, resolution.label()))
            .collect();
        let options: Vec<_> = labels
            .iter()
            .map(|(resolution, label)| (*resolution, label.as_str()))
            .collect();
        let choice = ui.add(Dropdown::new("Resolution", &mut mode.resolution, &options));
        let area = name.rect.union(choice.rect);
        crate::mark::show(ui, "", "Resolution", area);

        let rates = self
            .modes
            .iter()
            .copied()
            .chain([active])
            .filter(|option| option.resolution == mode.resolution)
            .map(|option| option.hz);
        let mut rates = rates.collect::<Vec<_>>();
        rates.sort_unstable();
        rates.dedup();
        if !rates.contains(&mode.hz) {
            match rates
                .iter()
                .min_by_key(|&&hz| (hz <= 1, hz.abs_diff(old_mode.hz)))
            {
                Some(hz) => mode.hz = *hz,
                None => rates.push(mode.hz),
            }
        }

        let name = ui.label("Refresh rate");
        let labels: Vec<_> = rates
            .into_iter()
            .rev()
            .map(|hz| (hz, Mode { hz, ..*mode }.refresh_label()))
            .collect();
        let options: Vec<_> = labels
            .iter()
            .map(|(hz, label)| (*hz, label.as_str()))
            .collect();
        let choice = ui.add(Dropdown::new("Refresh rate", &mut mode.hz, &options));
        let area = name.rect.union(choice.rect);
        crate::mark::show(ui, "", "Refresh rate", area);
    }

    fn poll_preview(&mut self) {
        let Some(preview) = &mut self.preview else {
            return;
        };
        let result = loop {
            match preview.updates.try_recv() {
                Ok(Update::Active(deadline)) => preview.deadline = Some(deadline),
                Ok(Update::Finished(result)) => break result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    break Err(
                        "The display preview ended unexpectedly. Check the current mode.".into(),
                    );
                }
            }
        };
        self.preview = None;
        self.next_poll = None;
        self.status = Some(result);
        self.draft = self.selected().map(|screen| screen.active().mode);
    }

    fn show_preview(&mut self, ui: &mut Ui) {
        let Some(preview) = &mut self.preview else {
            return;
        };
        if let Some(deadline) = preview.deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() || preview.decision.is_none() {
                ui.label("Finishing the display preview…");
                return;
            }

            let seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
            ui.label(format!(
                "Keep this mode? The previous mode will return in {seconds} s."
            ));
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add(Button::primary(Icon::Check, "Keep changes"))
                    .clicked()
                {
                    send_decision(preview, Decision::Keep);
                }
                if ui.add(Button::secondary(Icon::Close, "Revert")).clicked() {
                    send_decision(preview, Decision::Revert);
                }
            });
            ui.ctx().request_repaint_after(remaining.min(POLL_INTERVAL));
        } else {
            ui.label("Testing the display mode…");
        }
    }
}

fn send_decision(preview: &mut Preview, decision: Decision) {
    if let Some(sender) = preview.decision.take() {
        let _ = sender.send(decision);
    }
}

fn show_error(ui: &mut Ui, error: &str) {
    crate::center::failed(ui, error);
}
