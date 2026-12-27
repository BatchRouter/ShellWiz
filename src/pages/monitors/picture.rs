//! The picture of the displays, where they are dragged into place.

use super::*;

pub(super) struct Drag {
    index: usize,
    /// Where the pointer would put it, in desktop positions.
    at: (f32, f32),
    zoom: f32,
    origin: Pos2,
}

impl Monitors {
    pub(super) fn picture(&mut self, ui: &mut Ui, state: &State) {
        let colors = palette(ui.ctx());
        let (frame, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), PICTURE_HEIGHT), Sense::hover());
        ui.painter().rect(
            frame,
            10,
            colors.surface,
            Stroke::new(1.0_f32, colors.line),
            StrokeKind::Inside,
        );
        let groups = groups(&self.draft);
        let (zoom, origin) = match &self.drag {
            Some(drag) => (drag.zoom, drag.origin),
            None => fit(
                frame,
                &groups
                    .iter()
                    .map(|members| area(state, &self.draft, members[0]))
                    .collect::<Vec<_>>(),
            ),
        };
        let near = (12. / zoom) as i32;
        let movable = groups.len() > 1;
        for members in &groups {
            let lead = members
                .iter()
                .copied()
                .find(|&m| m == self.selected)
                .unwrap_or(members[0]);
            let first = members[0];
            // The dragged one is drawn where letting go would put it.
            let mut shown = self.draft.clone();
            if let Some(drag) = self.drag.as_ref().filter(|d| members.contains(&d.index)) {
                let desired = (drag.at.0 as i32, drag.at.1 as i32);
                place(state, &mut shown, drag.index, desired, near);
            }
            let place_now = area(state, &shown, first);
            let rect = Rect::from_min_size(
                origin + vec2(place_now.x as f32, place_now.y as f32) * zoom,
                vec2(place_now.w as f32, place_now.h as f32) * zoom,
            )
            .shrink(1.5);
            let sense = if movable {
                Sense::click_and_drag()
            } else {
                Sense::click()
            };
            let response = ui.interact(rect, Id::new(("display-box", first)), sense);
            let names: Vec<_> = members
                .iter()
                .map(|&m| state.monitors[m].name.as_str())
                .collect();
            let numbers: Vec<_> = members.iter().map(|m| (m + 1).to_string()).collect();
            let label = format!("Display {}, {}", numbers.join(" and "), names.join(" and "));
            response.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::Button,
                    true,
                    members.contains(&self.selected),
                    &label,
                )
            });
            let selected = members.contains(&self.selected);
            let main = shown[first].primary;
            let painter = ui.painter().with_clip_rect(frame);
            painter.rect(
                rect,
                7,
                if main { colors.active } else { colors.bg },
                Stroke::new(
                    if selected { 2.5_f32 } else { 1.0 },
                    if selected { colors.accent } else { colors.line },
                ),
                StrokeKind::Inside,
            );
            if response.has_focus() {
                // The chosen display already has an edge in this color.
                let ring = Stroke::new(1.0_f32, colors.text);
                painter.rect_stroke(rect.shrink(4.), 4, ring, StrokeKind::Inside);
            }
            let inside = painter.with_clip_rect(rect.intersect(frame));
            inside.text(
                rect.center() - vec2(0., 7. * crate::sizes::text(ui.ctx())),
                Align2::CENTER_CENTER,
                numbers.join(" · "),
                fonts::font(ui.ctx(), 19., fonts::HEADING),
                colors.text,
            );
            let detail = if main && movable {
                "Main display".to_owned()
            } else {
                names.join(", ")
            };
            inside.text(
                rect.center() + vec2(0., 13. * crate::sizes::text(ui.ctx())),
                Align2::CENTER_CENTER,
                detail,
                fonts::font(ui.ctx(), 11.5, fonts::REGULAR),
                colors.muted,
            );
            if response.clicked() || response.drag_started() {
                self.selected = lead;
                response.request_focus();
            }
            if response.drag_started() {
                let start = area(state, &self.draft, first);
                self.drag = Some(Drag {
                    index: first,
                    at: (start.x as f32, start.y as f32),
                    zoom,
                    origin,
                });
            }
            if let Some(drag) = self.drag.as_mut().filter(|d| d.index == first) {
                let moved = response.drag_delta() / drag.zoom;
                drag.at = (drag.at.0 + moved.x, drag.at.1 + moved.y);
                if response.drag_stopped() {
                    let desired = (drag.at.0 as i32, drag.at.1 as i32);
                    place(state, &mut self.draft, first, desired, near);
                    normalize(&mut self.draft);
                    self.drag = None;
                    self.note = None;
                }
            }
            if movable && response.has_focus() {
                self.arrows(ui, state, response.id, lead);
            }
        }
        if state.monitors.len() > 1 {
            if movable {
                center::muted(ui, "Drag the displays to arrange them.");
            }
            self.names(ui, state);
            self.sharing(ui, state);
        }
    }

    fn arrows(&mut self, ui: &mut Ui, state: &State, id: Id, index: usize) {
        // Otherwise the arrows move the focus to another control.
        ui.memory_mut(|memory| {
            let filter = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            };
            memory.set_focus_lock_filter(id, filter);
        });
        for (key, direction) in [
            (Key::ArrowLeft, (-1, 0)),
            (Key::ArrowRight, (1, 0)),
            (Key::ArrowUp, (0, -1)),
            (Key::ArrowDown, (0, 1)),
        ] {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, key)) {
                nudge(state, &mut self.draft, index, direction);
                self.note = None;
                ui.ctx().request_repaint();
            }
        }
    }

    /// Needed for displays that are off or share a box in the picture.
    fn names(&mut self, ui: &mut Ui, state: &State) {
        if !mirrored(&self.draft) && self.draft.iter().all(|item| item.on) {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            for (index, monitor) in state.monitors.iter().enumerate() {
                let off = if self.draft[index].on { "" } else { " (off)" };
                let text = format!("{}  {}{off}", index + 1, monitor.name);
                ui.selectable_value(&mut self.selected, index, text);
            }
        });
    }

    fn sharing(&mut self, ui: &mut Ui, state: &State) {
        if !state.can_mirror {
            return;
        }
        let all: Vec<usize> = (0..state.monitors.len()).collect();
        let possible = !resolutions(state, &all).is_empty();
        let was = mirrored(&self.draft);
        let mut same = was;
        ui.horizontal_wrapped(|ui| {
            wiz_ui::radio_value(ui, &mut same, false, "Extend");
            ui.add_enabled_ui(possible, |ui| {
                wiz_ui::radio_value(ui, &mut same, true, "Show the same on all");
            });
        });
        if !possible {
            center::muted(ui, "These displays have no picture size in common.");
        }
        if same != was {
            if same {
                mirror(state, &mut self.draft);
            } else {
                extend(state, &mut self.draft);
            }
            self.note = None;
        }
    }
}

/// How large one desktop position is drawn, and where 0,0 goes. Leaves room to
/// drag the largest display to either side and above or below.
fn fit(frame: Rect, areas: &[Area]) -> (f32, Pos2) {
    let left = areas.iter().map(|a| a.x).min().unwrap_or(0) as f32;
    let top = areas.iter().map(|a| a.y).min().unwrap_or(0) as f32;
    let right = areas.iter().map(|a| a.right()).max().unwrap_or(1) as f32;
    let bottom = areas.iter().map(|a| a.bottom()).max().unwrap_or(1) as f32;
    let room = |longest: Option<i32>| match longest {
        Some(longest) if areas.len() > 1 => longest as f32,
        _ => 0.,
    };
    let wide = right - left + 2. * room(areas.iter().map(|a| a.w).max());
    let high = bottom - top + room(areas.iter().map(|a| a.h).max());
    let zoom = ((frame.width() - 24.) / wide).min((frame.height() - 24.) / high);
    let middle = vec2(left + right, top + bottom) / 2.;
    (
        zoom,
        pos2(frame.center().x, frame.center().y) - middle * zoom,
    )
}
