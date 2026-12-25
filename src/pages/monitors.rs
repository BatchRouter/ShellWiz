//! Displays: arrangement, size, rotation and brightness.
#[path = "../linux/pages/monitors.rs"]
mod native;

use crate::center::{self, Job};
use eframe::egui::{
    self, Align2, ComboBox, EventFilter, Id, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind,
    Ui, pos2, vec2,
};
use native::{Group, Mode, Monitor, Output, Plan, Problem, State};
pub(crate) use native::{Light, brightness, set_brightness};
use std::time::{Duration, Instant};
use wiz_ui::{Button, Icon, fonts, palette, settings::settings_card};

#[path = "monitors/arrangement.rs"]
mod arrangement;
#[path = "monitors/brightness.rs"]
mod brightness;
#[path = "monitors/controls.rs"]
mod controls;
#[path = "monitors/draft.rs"]
mod draft;
#[path = "monitors/modes.rs"]
mod modes;
#[path = "monitors/picture.rs"]
mod picture;
use arrangement::*;
use brightness::*;
use draft::*;
use modes::*;
use picture::*;

const READ_INTERVAL: Duration = Duration::from_secs(2);
/// The desktop asks whether to keep a new layout, and goes back after this long.
const CONFIRM: Duration = Duration::from_secs(20);
/// At most 20 brightness changes a second reach the system.
const SLIDER_STEP: Duration = Duration::from_millis(50);
const PICTURE_HEIGHT: f32 = 210.;

#[derive(Default)]
pub struct Monitors {
    state: Option<Result<State, Problem>>,
    read: Job<Result<State, Problem>>,
    last_read: Option<Instant>,
    draft: Vec<Item>,
    /// The next answer replaces the draft without a remark.
    fresh: bool,
    selected: usize,
    drag: Option<Drag>,
    applying: Job<Result<(), String>>,
    /// When a new layout was applied, while the desktop may still be asking.
    asked: Option<Instant>,
    /// Why something did not happen.
    note: Option<&'static str>,
    to_apply: bool,
    lights: [Slider; 2],
    light_read: Job<[Option<u8>; 2]>,
    lights_read_at: Option<Instant>,
}

impl Monitors {
    /// False once it is known that this desktop has no display service.
    pub fn available(&self) -> bool {
        !matches!(self.state, Some(Err(Problem::Missing)))
    }

    pub fn show(&mut self, ui: &mut Ui) {
        self.follow_apply(ui);
        self.follow_displays(ui);
        ui.ctx().request_repaint_after(READ_INTERVAL);
        let state = match &self.state {
            Some(Ok(state)) => Some(state.clone()),
            Some(Err(Problem::Missing)) => None,
            Some(Err(Problem::Failed(error))) => {
                center::warning(ui, &format!("Could not read the displays. {error}"));
                None
            }
            None => {
                center::waiting(ui, "Reading the displays");
                None
            }
        };
        match &state {
            Some(state) if !state.monitors.is_empty() => {
                ui.add_enabled_ui(!self.applying.busy(), |ui| {
                    self.picture(ui, state);
                    self.apply_row(ui, state);
                    self.choices(ui, state);
                });
            }
            Some(_) => center::muted(ui, "No display is connected."),
            None => {}
        }
        self.brightness(ui);
        if let Some(state) = &state
            && !state.monitors.is_empty()
        {
            let reset = defaults(state, &self.draft);
            let enabled = !self.applying.busy() && reset != self.draft;
            if ui
                .add_enabled(
                    enabled,
                    Button::secondary(Icon::Refresh, "Reset to defaults"),
                )
                .clicked()
            {
                self.draft = reset;
                self.note = None;
                self.to_apply = true;
            }
        }
    }

    fn follow_displays(&mut self, ui: &Ui) {
        if let Some(result) = self.read.finished()
            && !self.applying.busy()
        {
            self.take(result);
        }
        if !self.applying.busy()
            && !self.read.busy()
            && self
                .last_read
                .is_none_or(|last| last.elapsed() >= READ_INTERVAL)
        {
            self.last_read = Some(Instant::now());
            self.read.start(ui, native::read);
        }
    }

    /// Changes being made are only dropped when the displays changed.
    fn take(&mut self, result: Result<State, Problem>) {
        let fresh = std::mem::take(&mut self.fresh);
        if !fresh && self.state.as_ref() == Some(&result) {
            return;
        }
        // The desktop went back, or something else changed the layout.
        if !fresh {
            self.asked = None;
        }
        if let Ok(state) = &result {
            let chosen = match &self.state {
                Some(Ok(old)) => {
                    if !fresh && plan_of(old, &self.draft) != plan_of(old, &draft_of(old)) {
                        self.note = Some("The displays changed, so your changes were dropped.");
                    }
                    old.monitors.get(self.selected).map(|m| m.ids.clone())
                }
                _ => None,
            };
            self.draft = draft_of(state);
            self.drag = None;
            self.selected = chosen
                .and_then(|ids| state.monitors.iter().position(|m| m.ids == ids))
                .or_else(|| self.draft.iter().position(|item| item.primary))
                .unwrap_or(0);
        }
        self.state = Some(result);
    }

    fn follow_apply(&mut self, ui: &Ui) {
        let Some(result) = self.applying.finished() else {
            return;
        };
        match result {
            Ok(()) => self.asked = Some(Instant::now()),
            Err(reason) => self.note = Some(refusal(&reason)),
        }
        // Show what the system really has now.
        self.fresh = true;
        self.last_read = None;
        self.read = Job::default();
        ui.ctx().request_repaint();
    }
}

#[cfg(test)]
#[path = "monitors/tests.rs"]
mod tests;
