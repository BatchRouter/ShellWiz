//! How a panel comes, changes and goes. Clicks always count for its final
//! place, and a panel on its way out is only a picture of itself.
use super::*;
use crate::{bar_edge::Dock, model::BarPosition};
use eframe::egui::{
    Context, Id, LayerId, Pos2, Stroke, StrokeKind, Vec2,
    emath::TSTransform,
    epaint::{ClippedShape, shape_transform::adjust_colors},
    layers::ShapeIdx,
};
use wiz_ui::motion::{self, Speed};

const OPEN_DROP: f32 = 12.0;
const CLOSE_DROP: f32 = 8.0;
const SMALL: f32 = 0.92;
/// A panel opened this long after a click on the taskbar belongs to it.
const CLICK_AGE: f64 = 0.5;
const ROUNDING: f32 = 12.0;

/// How a panel differs from its final picture.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Look {
    scale: f32,
    drop: f32,
    alpha: f32,
}

const REST: Look = Look {
    scale: 1.0,
    drop: 0.0,
    alpha: 1.0,
};
const UNBORN: Look = Look {
    scale: SMALL,
    drop: OPEN_DROP,
    alpha: 0.0,
};

/// The last change of direction, so that turning around goes on from there.
#[derive(Clone, Copy)]
struct Turn {
    opening: bool,
    from: Look,
    at: f32,
}

impl Turn {
    /// The look when `shown` of the panel is there.
    fn look(&self, shown: f32) -> Look {
        let (end, goal) = if self.opening {
            (1.0, REST)
        } else {
            let gone = Look {
                scale: self.from.scale,
                drop: CLOSE_DROP,
                alpha: 0.0,
            };
            (0.0, gone)
        };
        let left = end - self.at;
        let part = if left == 0.0 {
            1.0
        } else {
            ((shown - self.at) / left).clamp(0.0, 1.0)
        };
        if part >= 1.0 {
            return goal;
        }
        let between = |from: f32, to: f32| from + (to - from) * part;
        Look {
            scale: between(self.from.scale, goal.scale),
            drop: between(self.from.drop, goal.drop),
            alpha: between(self.from.alpha, goal.alpha),
        }
    }
}

/// Which panel is drawn, and whose it is.
type Content = (u8, String);

/// What to draw in this frame.
struct Shot {
    look: Look,
    /// The frame on its way, before `look` is applied.
    frame: Rect,
    content_alpha: f32,
    /// False for a panel that is on its way out.
    live: bool,
}

#[derive(Clone)]
struct State {
    turn: Turn,
    shown: f32,
    look: Look,
    content: Option<Content>,
    changes: u32,
    /// Counts openings, so that a new one does not glide from the last one.
    openings: u32,
    target: Rect,
    from: From,
    click: Option<(f32, f64)>,
    /// The shapes of the last frame in which the panel was open.
    kept: Vec<ClippedShape>,
    /// More of the window is visible than takes clicks.
    widened: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            turn: Turn {
                opening: false,
                from: UNBORN,
                at: 0.0,
            },
            shown: 0.0,
            look: UNBORN,
            content: None,
            changes: 0,
            openings: 0,
            target: Rect::NOTHING,
            from: From::Bar(None),
            click: None,
            kept: Vec::new(),
            widened: false,
        }
    }
}

impl State {
    fn clicked(&mut self, x: f32, now: f64) {
        self.click = Some((x, now));
    }

    fn click_at(&self, now: f64) -> Option<f32> {
        self.click
            .filter(|(_, then)| now - then < CLICK_AGE)
            .map(|(x, _)| x)
    }

    /// `open` is the panel that should be there and its final rectangle.
    /// Without `leaves`, a closed panel is gone at once.
    fn advance(
        &mut self,
        context: &Context,
        open: Option<(Content, Rect)>,
        from: From,
        leaves: bool,
    ) -> Option<Shot> {
        let opening = open.is_some();
        if opening && !self.turn.opening && self.shown == 0.0 {
            self.openings = self.openings.wrapping_add(1);
            self.content = None;
            self.turn = Turn {
                opening,
                from: UNBORN,
                at: 0.0,
            };
        } else if opening != self.turn.opening {
            self.turn = Turn {
                opening,
                from: self.look,
                at: self.shown,
            };
        }
        let speed = if opening || leaves {
            Speed::Panel
        } else {
            Speed::None
        };
        self.shown = motion::shown(context, "panel", opening, speed);
        if let Some((content, target)) = open {
            if self.content.as_ref() != Some(&content) {
                if self.content.is_some() {
                    self.changes = self.changes.wrapping_add(1);
                }
                self.from = from;
                self.content = Some(content);
            }
            self.target = target;
        } else if self.shown == 0.0 {
            self.look = UNBORN;
            self.kept.clear();
            return None;
        }
        self.look = self.turn.look(self.shown);
        Some(Shot {
            look: self.look,
            frame: motion::rect(context, ("panel", self.openings), self.target, Speed::Panel),
            content_alpha: motion::enter(context, "panel content", self.changes),
            live: opening,
        })
    }
}

/// Where a panel comes from and goes to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum From {
    /// The button on the taskbar, when it was opened by one.
    Bar(Option<f32>),
    /// Nowhere on the screen: it grows in its place.
    Middle,
}

/// Shrinks towards the button that opened the panel, along the side that is at
/// the bar, so that it never leaves the other sides of its final place.
fn transform(look: Look, frame: Rect, from: From, dock: Dock) -> TSTransform {
    let (anchor, drop) = match from {
        From::Bar(button) => {
            let along = button.unwrap_or(dock.along(frame.center()));
            let along = along.clamp(dock.start(frame), dock.end(frame));
            let anchor = match dock.edge {
                BarPosition::Bottom => vec2(along, frame.bottom()),
                BarPosition::Top => vec2(along, frame.top()),
                BarPosition::Left => vec2(frame.left(), along),
                BarPosition::Right => vec2(frame.right(), along),
            };
            (anchor, dock.out() * look.drop)
        }
        From::Middle => (frame.center().to_vec2(), Vec2::ZERO),
    };
    TSTransform::new(anchor * (1.0 - look.scale) + drop, look.scale)
}

/// Text is only sharp on whole pixels.
pub(in crate::app) fn whole_pixels(rect: Rect, scale: f32) -> Rect {
    let whole = |point: Pos2| pos2((point.x * scale).round(), (point.y * scale).round()) / scale;
    Rect::from_min_max(whole(rect.min), whole(rect.max))
}

fn next(context: &Context, layer: LayerId) -> ShapeIdx {
    context.graphics(|layers| {
        layers
            .get(layer)
            .map_or(ShapeIdx(0), |list| list.next_idx())
    })
}

/// Moves, cuts and fades what was painted from `from` up to `to`.
fn place(
    context: &Context,
    layer: LayerId,
    (from, to): (ShapeIdx, ShapeIdx),
    transform: TSTransform,
    cut: Option<Rect>,
    alpha: f32,
) {
    if transform == TSTransform::IDENTITY && cut.is_none() && alpha >= 1.0 {
        return;
    }
    context.graphics_mut(|layers| {
        let list = layers.entry(layer);
        for index in from.0..to.0 {
            list.mutate_shape(ShapeIdx(index), |clipped| {
                if let Some(cut) = cut {
                    clipped.clip_rect = clipped.clip_rect.intersect(cut);
                }
                clipped.clip_rect = transform.mul_rect(clipped.clip_rect);
                clipped.shape.transform(transform);
                if alpha < 1.0 {
                    adjust_colors(&mut clipped.shape, move |color| {
                        if *color != egui::Color32::PLACEHOLDER {
                            *color = color.gamma_multiply(alpha);
                        }
                    });
                }
            });
        }
    });
}

/// What the window has to show after a panel was drawn.
pub(in crate::app) struct Drawn {
    pub(in crate::app) action: Option<Action>,
    /// Where the open panel takes clicks.
    pub(in crate::app) shaped: Rect,
    /// Where the window has to be visible as well, without taking clicks.
    pub(in crate::app) also: Option<Rect>,
}

impl App {
    pub(in crate::app) fn draw_panel(&mut self, ui: &mut Ui, bar: Rect, popup: Rect) -> Drawn {
        let context = ui.ctx().clone();
        let dock = Dock::of(&self.model.appearance);
        let memory = Id::new("panel motion");
        let mut state: State = context
            .data_mut(|data| data.remove_temp(memory))
            .unwrap_or_default();
        let (now, released) = context.input(|input| {
            let pointer = &input.pointer;
            let released = pointer.any_released().then(|| pointer.interact_pos());
            (input.time, released.flatten())
        });
        if let Some(pos) = released.filter(|pos| bar.contains(*pos)) {
            state.clicked(dock.along(pos), now);
        }
        let open = (self.model.panel != Panel::Closed).then(|| {
            let whose = self
                .previews
                .as_ref()
                .map(surfaces::Previews::key)
                .or_else(|| self.window_picker.as_ref().map(surfaces::WindowPicker::key));
            let content = (self.model.panel as u8, whose.unwrap_or_default().to_owned());
            (content, popup)
        });
        let button = self
            .previews
            .as_ref()
            .map(surfaces::Previews::center_x)
            .or_else(|| state.click_at(now));
        let from = if self.launcher_open() {
            From::Middle
        } else {
            From::Bar(button)
        };
        // Where nothing shows through, the window is cut to the panel instead.
        let solid = self.mode.floating() && !crate::motion::blends();
        let mut drawn = Drawn {
            action: None,
            shaped: popup,
            also: None,
        };
        if let Some(shot) = state.advance(&context, open, from, !solid) {
            let moved = transform(shot.look, shot.frame, state.from, dock);
            let on_screen = moved.mul_rect(shot.frame);
            drawn.action = self.paint_panel(ui, &mut state, &shot, moved, solid);
            if solid {
                drawn.shaped = on_screen;
            } else if !shot.live || on_screen != popup {
                drawn.also = Some(on_screen);
            }
        }
        context.data_mut(|data| data.insert_temp(memory, state));
        drawn
    }

    fn paint_panel(
        &mut self,
        ui: &mut Ui,
        state: &mut State,
        shot: &Shot,
        moved: TSTransform,
        solid: bool,
    ) -> Option<Action> {
        let context = ui.ctx().clone();
        let palette = wiz_ui::palette(&context);
        let layer = ui.layer_id();
        let changing = shot.frame != state.target || shot.content_alpha < 1.0;
        let back = next(&context, layer);
        if !self.mode.floating() {
            let shade = egui::Color32::from_black_alpha(30);
            ui.painter().rect_filled(shot.frame.expand(3.), 15, shade);
        }
        if solid || changing {
            ui.painter()
                .rect_filled(shot.frame, ROUNDING, palette.panel);
        }
        let content = next(&context, layer);
        let mut action = None;
        if shot.live {
            let mut pane = region(ui, state.target, "popup");
            action = self.pane(&mut pane);
            let end = next(&context, layer);
            state.kept = context.graphics(|layers| {
                let all = layers.get(layer).into_iter().flat_map(|l| l.all_entries());
                all.take(end.0).skip(content.0).cloned().collect()
            });
        } else {
            context.graphics_mut(|layers| {
                for kept in &state.kept {
                    layers.entry(layer).add(kept.clip_rect, kept.shape.clone());
                }
            });
        }
        let front = next(&context, layer);
        if changing {
            let line = Stroke::new(1.0_f32, palette.line);
            ui.painter()
                .rect_stroke(shot.frame, ROUNDING, line, StrokeKind::Inside);
        }
        let end = next(&context, layer);
        let alpha = shot.look.alpha;
        let under = if solid { 1.0 } else { alpha };
        place(&context, layer, (back, content), moved, None, under);
        let cut = changing.then_some(shot.frame);
        let faded = alpha * shot.content_alpha;
        place(&context, layer, (content, front), moved, cut, faded);
        place(&context, layer, (front, end), moved, None, alpha);
        action
    }

    /// Lets a moving panel be seen outside the place that takes clicks.
    pub(in crate::app) fn show_around_panel(&self, context: &Context, also: Option<Rect>) {
        let memory = Id::new("panel motion");
        let widened = context.data_mut(|data| {
            let state = data.get_temp_mut_or_default::<State>(memory);
            let widened = state.widened;
            state.widened = also.is_some();
            widened
        });
        if widened || also.is_some() {
            let scale = context.pixels_per_point();
            crate::motion::also_show(self.host.handle, also.map(|area| area * scale));
        }
    }
}

#[cfg(test)]
#[path = "panel_motion/tests.rs"]
mod tests;
