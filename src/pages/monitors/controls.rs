//! The settings of the chosen display and the buttons to apply them.

use super::*;

const TURNS: [(u32, &str); 4] = [
    (0, "Landscape"),
    (3, "Portrait left"),
    (1, "Portrait right"),
    (2, "Upside down"),
];

impl Monitors {
    pub(super) fn choices(&mut self, ui: &mut Ui, state: &State) {
        let index = self.selected.min(state.monitors.len() - 1);
        let monitor = &state.monitors[index];
        let title = if state.monitors.len() > 1 {
            format!("{}  {}", index + 1, monitor.name)
        } else {
            monitor.name.clone()
        };
        let before = self.draft.clone();
        let draft = &mut self.draft;
        settings_card(ui, &title, None, |ui| {
            let same = mirrored(draft);
            if state.monitors.len() > 1 && !same {
                let count = draft.iter().filter(|item| item.on).count();
                let mut on = draft[index].on;
                ui.add_enabled_ui(!on || count > 1, |ui| {
                    crate::desktop::switch_row(ui, "Use this display", &mut on);
                });
                set_on(state, draft, index, on);
            }
            if !draft[index].on {
                return;
            }
            size_rows(ui, state, draft, index);
            if monitor.underscan.is_some() {
                crate::desktop::switch_row(ui, "Adjust for TV", &mut draft[index].underscan);
            }
            if groups(draft).len() > 1 {
                let was = draft[index].primary;
                let mut main = was;
                ui.add_enabled_ui(!was, |ui| {
                    crate::desktop::switch_row(ui, "Main display", &mut main);
                });
                if main && !was {
                    set_main(draft, index);
                }
            }
        });
        if self.draft != before {
            // A display that is off has no place, so only its switch moves others.
            settle(state, &before, &mut self.draft);
            self.note = None;
        }
    }

    /// Apply and Cancel while something is changed, and what came of it.
    pub(super) fn apply_row(&mut self, ui: &mut Ui, state: &State) {
        if state.trial {
            let left = self
                .asked
                .map_or(CONFIRM, |at| CONFIRM.saturating_sub(at.elapsed()));
            center::muted(
                ui,
                &format!(
                    "Keep this layout? The old one comes back in {} seconds.",
                    left.as_secs().max(1)
                ),
            );
            ui.ctx().request_repaint_after(Duration::from_millis(250));
            ui.horizontal(|ui| {
                let answers = [
                    (Button::primary(Icon::Check, "Keep"), true),
                    (Button::secondary(Icon::Refresh, "Go back"), false),
                ];
                for (button, on) in answers {
                    if ui.add(button).clicked() {
                        native::keep(on);
                        self.last_read = None;
                    }
                }
            });
            return;
        }
        let saved = draft_of(state);
        if plan_of(state, &self.draft) != plan_of(state, &saved) {
            let row = ui.horizontal(|ui| {
                let apply = Button::primary(Icon::Check, "Apply");
                if ui.add_enabled(self.drag.is_none(), apply).clicked() {
                    self.note = None;
                    self.asked = None;
                    let plan = plan_of(state, &self.draft);
                    self.applying.start(ui, move || native::apply(&plan));
                }
                if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                    self.draft = saved;
                    self.note = None;
                }
            });
            if std::mem::take(&mut self.to_apply) {
                row.response.scroll_to_me(Some(egui::Align::Center));
            }
        } else if self.asked.is_some_and(|at| at.elapsed() < CONFIRM) {
            center::muted(ui, "Answer the question on the screen to keep this.");
        }
        if let Some(note) = self.note {
            center::warning(ui, note);
        }
    }
}

/// Resolution, refresh rate, scale and rotation of one display.
fn size_rows(ui: &mut Ui, state: &State, draft: &mut [Item], index: usize) {
    let monitor = &state.monitors[index];
    let current = draft[index].mode;
    let size = pixels(&monitor.modes[current]);
    let text = |(w, h): (i32, i32)| format!("{w} × {h}");

    let mut chosen = size;
    let sizes = resolutions(state, &group_of(draft, index));
    center::row(ui, "Resolution", "", |ui| {
        ComboBox::from_id_salt("resolution")
            .selected_text(text(size))
            .width(170.)
            .show_ui(ui, |ui| {
                for size in sizes {
                    ui.selectable_value(&mut chosen, size, text(size));
                }
            });
    });
    if chosen != size {
        set_resolution(state, draft, index, chosen);
        return;
    }

    let mut mode = current;
    center::row(ui, "Refresh rate", "", |ui| {
        ComboBox::from_id_salt("refresh")
            .selected_text(hertz(monitor.modes[current].refresh))
            .width(170.)
            .show_ui(ui, |ui| {
                for rate in rates(monitor, size, current) {
                    ui.selectable_value(&mut mode, rate, hertz(monitor.modes[rate].refresh));
                }
            });
    });
    if mode != current {
        draft[index].mode = mode;
        set_scale(state, draft, index, draft[index].scale);
    }

    let percent = |scale: f64| format!("{} %", (scale * 100.).round());
    let mut scale = draft[index].scale;
    let offered = scales(state, draft, index);
    center::row(ui, "Scale", "", |ui| {
        ComboBox::from_id_salt("scale")
            .selected_text(percent(scale))
            .width(170.)
            .show_ui(ui, |ui| {
                for choice in offered {
                    ui.selectable_value(&mut scale, choice, percent(choice));
                }
            });
    });
    if !same_scale(scale, draft[index].scale) {
        set_scale(state, draft, index, scale);
    }

    let mut turn = draft[index].transform;
    let name = |turn| {
        TURNS
            .iter()
            .find(|(value, _)| *value == turn)
            .map_or("Flipped", |(_, name)| name)
    };
    center::row(ui, "Rotation", "", |ui| {
        ComboBox::from_id_salt("rotation")
            .selected_text(name(turn))
            .width(170.)
            .show_ui(ui, |ui| {
                for (value, name) in TURNS {
                    ui.selectable_value(&mut turn, value, name);
                }
            });
    });
    if turn != draft[index].transform {
        for member in group_of(draft, index) {
            draft[member].transform = turn;
        }
    }
}
