//! The panel. It reads the list in memory and nothing else.

use super::{
    list::{Clip, Content},
    save_pins, state,
};
use crate::{Action, model::Model};
use eframe::egui::{
    self, Align, Id, Key, Layout, Modifiers, Rect, Sense, TextureHandle, Ui, WidgetInfo,
    WidgetType, pos2, vec2,
};
use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::SystemTime,
};
use wiz_ui::{Button, Icon, Role};

const INSET: f32 = 16.0;
const PADDING: f32 = 10.0;
const ROW_TEXT: f32 = 66.0;
const ROW_PICTURE: f32 = 72.0;
const BUTTONS: f32 = 96.0;
/// The most letters of a text that are laid out for its row.
const SHOWN: usize = 400;

#[derive(Default)]
struct View {
    query: String,
    selected: usize,
    /// Set when the panel opens: the field gets the keyboard.
    fresh: bool,
    previews: HashMap<u64, TextureHandle>,
    said: Option<&'static str>,
    /// The entry that stays selected while it moves.
    follow: Option<u64>,
}

static VIEW: Mutex<Option<View>> = Mutex::new(None);

/// A new opening starts with an empty search at the top.
pub fn opened() {
    let mut view = VIEW.lock().unwrap_or_else(PoisonError::into_inner);
    let previews = view.take().map(|view| view.previews).unwrap_or_default();
    *view = Some(View {
        fresh: true,
        previews,
        ..View::default()
    });
    state().history.trim(SystemTime::now());
}

enum Wish {
    Choose(u64),
    Pin(u64, bool),
    Remove(u64),
    Clear,
}

pub fn show(ui: &mut Ui, model: &mut Model) -> Option<Action> {
    let on = model.appearance.clipboard_history;
    let palette = wiz_ui::palette(ui.ctx());
    let surface = ui.max_rect();
    ui.painter().rect(
        surface,
        11.0,
        palette.panel,
        egui::Stroke::new(1.0_f32, palette.line),
        egui::StrokeKind::Inside,
    );
    let mut view = VIEW.lock().unwrap_or_else(PoisonError::into_inner);
    let view = view.get_or_insert_default();
    let inner = surface.shrink(INSET);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    ui.set_clip_rect(surface);
    let ui = &mut ui;
    ui.set_width(inner.width());
    let (unpinned, problem) = {
        let now = state();
        (now.history.unpinned(), now.problem.clone())
    };
    let mut wish = None;
    ui.horizontal(|ui| {
        ui.heading("Clipboard history");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clear = Button::secondary(Icon::Trash, "Clear");
            if on && ui.add_enabled(unpinned, clear).clicked() {
                wish = Some(Wish::Clear);
            }
        });
    });
    ui.add_space(8.0);
    if !on {
        middle(
            ui,
            "Clipboard history is off. Nothing that you copy is read.",
        );
        ui.vertical_centered(|ui| {
            if ui.add(Button::primary(Icon::Check, "Turn on")).clicked() {
                model.appearance.clipboard_history = true;
                // Settings save by themselves, a panel has to ask.
                model.save();
            }
        });
        return None;
    }
    if let Some(sentence) = problem.as_deref().or(view.said) {
        ui.colored_label(palette.accent, sentence);
    }
    let field = Id::new("clipboard search");
    let keys = keys(ui, field);
    let typed = wiz_ui::text_edit(ui, &mut view.query)
        .id(field)
        .hint_text("Type to filter")
        .desired_width(f32::INFINITY)
        .show(ui)
        .response;
    if view.fresh {
        typed.request_focus();
        view.fresh = false;
    }
    if typed.changed() {
        view.selected = 0;
    }
    let clips = state().history.search(&view.query);
    view.previews
        .retain(|id, _| clips.iter().any(|clip| clip.id == *id));
    if let Some(id) = view.follow.take() {
        view.selected = clips.iter().position(|clip| clip.id == id).unwrap_or(0);
    }
    view.selected = step(view.selected, keys.step, clips.len());
    if let Some(clip) = clips.get(view.selected) {
        if keys.choose {
            wish = Some(Wish::Choose(clip.id));
        } else if keys.remove {
            wish = Some(Wish::Remove(clip.id));
        } else if keys.pin {
            wish = Some(Wish::Pin(clip.id, !clip.pinned));
        }
    }
    ui.add_space(8.0);
    if clips.is_empty() {
        let sentence = if view.query.is_empty() {
            "Nothing copied yet."
        } else {
            "Nothing matches."
        };
        middle(ui, sentence);
    } else {
        let room = ui.available_height() - 24.0;
        egui::ScrollArea::vertical()
            .max_height(room)
            .min_scrolled_height(room)
            .auto_shrink([false, false])
            .animated(false)
            .show(ui, |ui| {
                for (place, clip) in clips.iter().enumerate() {
                    let selected = place == view.selected;
                    let (response, asked) = row(ui, clip, selected, &mut view.previews);
                    if selected && keys.step != 0 {
                        response.scroll_to_me(None);
                    }
                    wish = asked.or(wish.take());
                }
            });
        ui.weak("Enter copies, Ctrl+P pins, Delete removes.");
    }
    wish.and_then(|wish| carry_out(wish, view))
}

fn middle(ui: &mut Ui, sentence: &str) {
    ui.add_space(96.0);
    ui.vertical_centered(|ui| ui.label(sentence));
    ui.add_space(16.0);
}

struct Keys {
    step: isize,
    choose: bool,
    remove: bool,
    pin: bool,
}

/// Taken before the field sees them, and only while it has the keyboard, so
/// that Enter on a button still presses that button.
fn keys(ui: &Ui, field: Id) -> Keys {
    let typing = ui.memory(|memory| memory.has_focus(field));
    ui.input_mut(|input| {
        let mut take = |modifiers, key| typing && input.consume_key(modifiers, key);
        let down = take(Modifiers::NONE, Key::ArrowDown);
        let up = take(Modifiers::NONE, Key::ArrowUp);
        Keys {
            step: isize::from(down) - isize::from(up),
            choose: take(Modifiers::NONE, Key::Enter),
            remove: take(Modifiers::NONE, Key::Delete),
            pin: take(Modifiers::COMMAND, Key::P),
        }
    })
}

/// Stops at both ends.
fn step(selected: usize, step: isize, count: usize) -> usize {
    selected
        .saturating_add_signed(step)
        .min(count.saturating_sub(1))
}

fn row(
    ui: &mut Ui,
    clip: &Clip,
    selected: bool,
    previews: &mut HashMap<u64, TextureHandle>,
) -> (egui::Response, Option<Wish>) {
    let palette = wiz_ui::palette(ui.ctx());
    let height = match clip.content {
        Content::Text(_) => ROW_TEXT,
        Content::Picture(_) => ROW_PICTURE,
    };
    let width = ui.available_width() - 8.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let name = match &clip.content {
        Content::Text(text) => text.chars().take(80).collect(),
        Content::Picture(picture) => format!("Picture, {} × {}", picture.size[0], picture.size[1]),
    };
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &name));
    let fill = if selected {
        palette.active
    } else if response.hovered() {
        palette.hover
    } else {
        palette.surface
    };
    ui.painter().rect_filled(rect, 8.0, fill);
    let body = Rect::from_min_max(
        rect.min + vec2(PADDING, 6.0),
        pos2(rect.right() - BUTTONS, rect.bottom() - 6.0),
    );
    match &clip.content {
        Content::Text(text) => {
            let start: String = text.trim().chars().take(SHOWN).collect();
            let font = egui::TextStyle::Body.resolve(ui.style());
            let mut job = egui::text::LayoutJob::simple(start, font, palette.text, body.width());
            job.wrap.max_rows = 3;
            job.wrap.break_anywhere = true;
            let galley = ui.painter().layout_job(job);
            ui.painter()
                .with_clip_rect(body)
                .galley(body.min, galley, palette.text);
        }
        Content::Picture(picture) => {
            let texture = previews.entry(clip.id).or_insert_with(|| {
                let image =
                    egui::ColorImage::from_rgba_unmultiplied(picture.small, &picture.pixels);
                ui.ctx()
                    .load_texture("clipboard", image, egui::TextureOptions::LINEAR)
            });
            let full = vec2(picture.small[0] as f32, picture.small[1] as f32);
            let size = full * (96.0 / full.x).min(body.height() / full.y).min(1.0);
            let place =
                Rect::from_min_size(pos2(body.left(), body.center().y - size.y / 2.0), size);
            let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
            ui.painter()
                .image(texture.id(), place, uv, egui::Color32::WHITE);
            ui.painter().text(
                pos2(body.left() + 108.0, body.center().y),
                egui::Align2::LEFT_CENTER,
                &name,
                egui::TextStyle::Body.resolve(ui.style()),
                palette.text,
            );
        }
    }
    let mut wish = response.clicked().then_some(Wish::Choose(clip.id));
    let buttons = Rect::from_min_max(
        pos2(body.right(), rect.top()),
        pos2(rect.right() - 4.0, rect.bottom()),
    );
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt(clip.id)
            .max_rect(buttons)
            .layout(Layout::right_to_left(Align::Center)),
        |ui| {
            if ui.add(Button::icon(Icon::Close, "Remove")).clicked() {
                wish = Some(Wish::Remove(clip.id));
            }
            let label = if clip.pinned { "Unpin" } else { "Pin" };
            let role = if clip.pinned {
                Role::Secondary
            } else {
                Role::Quiet
            };
            if ui.add(Button::new(role, None, label)).clicked() {
                wish = Some(Wish::Pin(clip.id, !clip.pinned));
            }
        },
    );
    ui.add_space(2.0);
    (response, wish)
}

fn carry_out(wish: Wish, view: &mut View) -> Option<Action> {
    view.said = None;
    // A click on a button took the keyboard from the field.
    view.fresh = true;
    let mut now = state();
    match wish {
        Wish::Choose(id) => {
            let content = now.history.choose(id, SystemTime::now())?;
            // Offered outside the lock: the listener may want it meanwhile.
            let listener = now.listener.clone();
            drop(now);
            match listener.map(|listener| listener.offer(&content)) {
                Some(Ok(())) => return Some(Action::Dismiss),
                Some(Err(error)) => crate::log(&error),
                None => {}
            }
            view.said = Some("That could not be copied.");
            return None;
        }
        Wish::Pin(id, on) => {
            if !now.history.pin(id, on) {
                view.said = Some("Too much is pinned already.");
                return None;
            }
            view.follow = Some(id);
        }
        Wish::Remove(id) => now.history.remove(id),
        Wish::Clear => now.history.clear(),
    }
    drop(now);
    save_pins();
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selection_stops_at_both_ends() {
        assert_eq!(step(0, -1, 3), 0);
        assert_eq!(step(0, 1, 3), 1);
        assert_eq!(step(2, 1, 3), 2);
        assert_eq!(step(5, 0, 3), 2);
        assert_eq!(step(0, 1, 0), 0);
    }
}
