//! The window of the keys on the screen: along the whole lower edge, or small
//! and dragged to where it is out of the way. It takes clicks and touch, and
//! never the keyboard, so what is typed goes to the app in use.

use super::*;
use crate::screen_keys::{self, draw::Keyboard, native};
use crate::wm;
use eframe::egui::{Pos2, Sense, Vec2, ViewportCommand};
use wiz_ui::{fonts, icons::Icon};

pub(crate) const TITLE: &str = "On-screen keyboard";
/// The strip above the keys, where it is taken hold of.
const GRIP: f32 = 38.;
const ROWS: f32 = 5.;
const EDGE: f32 = 8.;
/// The widest a floating one is.
const FLOATING: f32 = 860.;

#[derive(Default)]
pub(crate) struct KeysWindow {
    keyboard: Keyboard,
    place: Option<Rect>,
    /// What the place was found for.
    floating: bool,
    /// Where a floating one was dragged to, while the program runs.
    moved: Option<Pos2>,
    /// Where the pointer took hold.
    hold: Option<Pos2>,
    dressed: Option<Rect>,
}

/// Where the keys go in the free part of a display.
fn place(free: Rect, floating: bool, room: f32, moved: Option<Pos2>) -> Rect {
    let row = if floating { 46. } else { 54. } * room.max(1.);
    let height = (GRIP + ROWS * row + 2. * EDGE).min(free.height() * 0.6);
    let width = if floating {
        FLOATING.min(free.width() - 2. * EDGE)
    } else {
        free.width()
    };
    let size = vec2(width, height).round();
    let low = pos2(free.center().x - size.x / 2., free.bottom() - size.y);
    let at = moved.filter(|_| floating).unwrap_or(if floating {
        low - vec2(0., 2. * EDGE)
    } else {
        low
    });
    // A display may have become smaller since it was dragged there.
    let most = free.max - size;
    let at = pos2(
        at.x.clamp(free.left(), most.x.max(free.left())),
        at.y.clamp(free.top(), most.y.max(free.top())),
    );
    Rect::from_min_size(at.round(), size)
}

/// The free part of the display with the window in use.
fn free(scale: f32) -> Rect {
    let windows = wm::get();
    let free = windows.free_around(windows.active());
    let [left, top, right, bottom] = free
        .unwrap_or_else(|| windows.work_area())
        .map(|side| side as f32 / scale);
    Rect::from_min_max(pos2(left, top), pos2(right, bottom))
}

impl App {
    pub(crate) fn toggle_screen_keys(&mut self) {
        if !native::possible() {
            self.model.message(native::NOT_HERE);
            self.panel(Panel::Notifications);
            return;
        }
        screen_keys::toggle();
    }

    pub(super) fn show_screen_keys(&mut self, ctx: &egui::Context) {
        if native::take_text_touched() && self.model.appearance.keys_on_touch {
            screen_keys::show(true);
        }
        if !screen_keys::is_open() {
            if self.keys.place.take().is_some() {
                self.keys.keyboard.presses.clear();
                self.keys.dressed = None;
                native::rest();
            }
            return;
        }
        let scale = ctx.pixels_per_point();
        let floating = self.model.appearance.keys_floating;
        if self.keys.floating != floating {
            self.keys.floating = floating;
            self.keys.place = None;
        }
        // Found once: a docked one takes room from the free part itself.
        let room = crate::sizes::room(ctx);
        let moved = self.keys.moved;
        let area = *self
            .keys
            .place
            .get_or_insert_with(|| place(free(scale), floating, room, moved));
        if self.keys.dressed.replace(area) != Some(area) {
            crate::native::dress_keys(TITLE, area * scale, floating);
        }
        let ours = wm::ours::get().is_some();
        let builder = egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top()
            .with_active(false)
            // Other window managers would give it the keyboard at a click.
            .with_override_redirect(!ours)
            .with_position(area.min)
            .with_inner_size(area.size());
        let id = egui::ViewportId::from_hash_of(TITLE);
        ctx.show_viewport_immediate(id, builder, |ui, _| {
            crate::access::window(ui.ctx(), TITLE);
            if ui.input(|input| input.viewport().close_requested()) {
                screen_keys::show(false);
            }
            let whole = ui.max_rect();
            crate::depth::elsewhere((area * scale).min, || {
                self.draw_keys(ui, whole, area, floating);
            });
            if ui.input(|input| input.pointer.any_down()) {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::MousePassthrough(false));
            }
        });
    }

    fn draw_keys(&mut self, ui: &mut Ui, whole: Rect, area: Rect, floating: bool) {
        let colors = wiz_ui::palette(ui.ctx());
        let card = whole.shrink(1.);
        let round = if floating { 14. } else { 0. };
        crate::depth::panel(ui.painter(), card, round, colors.panel, colors.line);
        let inside = card.shrink(EDGE);
        let strip = Rect::from_min_size(inside.min, vec2(inside.width(), GRIP - EDGE));
        self.grip(ui, strip, area, floating);
        let keys = Rect::from_min_max(pos2(inside.left(), inside.top() + GRIP), inside.max);
        let layout = native::layout();
        if layout.keys.is_empty() {
            let font = fonts::font(ui.ctx(), 14., fonts::LABEL);
            ui.painter().text(
                keys.center(),
                egui::Align2::CENTER_CENTER,
                "The keyboard layout is being read.",
                font,
                colors.muted,
            );
            return;
        }
        let outcome = self.keys.keyboard.show(ui, keys, &layout);
        for stroke in outcome.send {
            native::send(stroke);
        }
        if outcome.hide {
            screen_keys::show(false);
        }
    }

    /// The strip that moves a floating one, and the button that docks it.
    fn grip(&mut self, ui: &mut Ui, strip: Rect, area: Rect, floating: bool) {
        let colors = wiz_ui::palette(ui.ctx());
        let (name, icon) = if floating {
            ("Dock at the bottom", Icon::Display)
        } else {
            ("Make small and movable", Icon::Grid)
        };
        let side = strip.height();
        let button =
            Rect::from_min_size(pos2(strip.right() - side, strip.top()), Vec2::splat(side));
        if floating {
            let rest = Rect::from_min_max(strip.min, pos2(button.left() - EDGE, strip.bottom()));
            let held = ui.interact(rest, ui.id().with("keys grip"), Sense::drag());
            let line = Rect::from_center_size(strip.center(), vec2(64., 4.));
            ui.painter().rect_filled(line, 2., colors.line);
            self.drag(ui.ctx(), &held, area);
        }
        let response = ui.put(button, wiz_ui::Button::icon(icon, name));
        if crate::access::button(response, name).clicked() {
            self.model.appearance.keys_floating = !floating;
            self.model.save();
        }
    }

    fn drag(&mut self, ctx: &egui::Context, held: &egui::Response, area: Rect) {
        if held.drag_started() {
            self.keys.hold = held.interact_pointer_pos();
        }
        if !held.dragged() {
            self.keys.hold = None;
            return;
        }
        let (Some(at), Some(hold)) = (held.interact_pointer_pos(), self.keys.hold) else {
            return;
        };
        // The pointer is told from the window, which has moved along.
        let by = at - hold;
        if by == Vec2::ZERO {
            return;
        }
        let scale = ctx.pixels_per_point();
        let to = place(
            free(scale),
            true,
            crate::sizes::room(ctx),
            Some(area.min + by),
        );
        self.keys.moved = Some(to.min);
        self.keys.place = Some(to);
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docked_fills_the_width_and_floating_stays_on_the_screen() {
        let free = Rect::from_min_max(pos2(0., 0.), pos2(1366., 728.));
        let docked = place(free, false, 1., Some(pos2(5., 5.)));
        assert_eq!(
            (docked.left(), docked.right(), docked.bottom()),
            (0., 1366., 728.)
        );
        assert!(docked.height() >= GRIP + ROWS * 46.);
        let small = place(free, true, 1., None);
        assert_eq!(small.width(), FLOATING);
        assert!(free.contains_rect(small));
        let dragged = place(free, true, 1., Some(pos2(4000., -50.)));
        assert_eq!((dragged.right(), dragged.top()), (1366., 0.));
        let phone = Rect::from_min_max(pos2(0., 0.), pos2(480., 400.));
        assert!(phone.contains_rect(place(phone, true, 1.25, None)));
        assert!(place(phone, false, 1.25, None).height() <= 240.);
    }
}
