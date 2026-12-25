#[cfg_attr(target_os = "linux", path = "linux/display.rs")]
mod native;
mod preview;

use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use eframe::egui::{ComboBox, RichText, Ui};
use shellwiz::OS;
use wiz_ui::{Button, Icon, palette, settings::settings_card};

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
        ComboBox::from_id_salt("display_target")
            .selected_text(
                self.selected()
                    .map_or_else(|| "Choose a display".into(), Screen::label),
            )
            .width(ui.available_width().min(340.0))
            .truncate()
            .show_ui(ui, |ui| {
                for (index, screen) in self.desktop.iter().enumerate() {
                    ui.selectable_value(&mut selection, Some(index), screen.label());
                }
            });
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
        resolutions.push(active.resolution);
        resolutions.sort_unstable();
        resolutions.dedup();

        let old_mode = *mode;
        let name = ui.label("Resolution");
        let choice = ComboBox::from_id_salt("display_resolution")
            .selected_text(mode.resolution.label())
            .width(160.0)
            .show_ui(ui, |ui| {
                for resolution in resolutions.into_iter().rev() {
                    ui.selectable_value(&mut mode.resolution, resolution, resolution.label());
                }
            });
        let area = name.rect.union(choice.response.rect);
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
        if !rates.contains(&mode.hz)
            && let Some(hz) = rates
                .iter()
                .min_by_key(|&&hz| (hz <= 1, hz.abs_diff(old_mode.hz)))
        {
            mode.hz = *hz;
        }

        let name = ui.label("Refresh rate");
        let choice = ComboBox::from_id_salt("display_refresh")
            .selected_text(mode.refresh_label())
            .width(160.0)
            .show_ui(ui, |ui| {
                for hz in rates.into_iter().rev() {
                    let label = Mode { hz, ..*mode }.refresh_label();
                    ui.selectable_value(&mut mode.hz, hz, label);
                }
            });
        let area = name.rect.union(choice.response.rect);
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
    ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
}
