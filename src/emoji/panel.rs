//! The panel: search, groups and the grid.

use super::{
    atlas::{Atlas, SIDE},
    list::{self, Entry},
    native::{self, Pictures, Reply, Sent},
    used::Used,
};
use crate::Action;
use eframe::egui::{
    self, Align, Color32, ColorImage, FontId, Id, Key, Layout, Modifiers, Rect, Sense,
    TextureHandle, TextureOptions, Ui, WidgetInfo, WidgetType, pos2, vec2,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};
use wiz_ui::{Button, Icon};

const INSET: f32 = 16.0;
const CELL: f32 = 40.0;
/// The picture inside a cell.
const PICTURE: f32 = 30.0;
const TAB: f32 = 30.0;
/// The tab before the groups.
const RECENT: usize = usize::MAX;
const LONG_PRESS: f64 = 0.6;
const COPIED_STAYS: Duration = Duration::from_millis(1800);
const PLAIN_ONLY: &str =
    "This system has no color emoji font that can be used, so only plain signs are shown.";

#[derive(Default)]
struct Picture {
    loader: Option<Pictures>,
    texture: Option<TextureHandle>,
    atlas: Option<Atlas>,
    /// The signs the color font has. None until it was read, and then
    /// `Some(None)` when there is no usable font.
    drawable: Option<Option<HashSet<&'static str>>>,
    asked: HashSet<&'static str>,
    ready: HashSet<&'static str>,
    /// What a plain font can draw, asked once for each sign.
    plain: HashMap<&'static str, bool>,
    /// The frame in which the font of the system came.
    since: u64,
}

#[derive(Default)]
struct View {
    query: String,
    tab: Option<usize>,
    selected: usize,
    /// The field gets the keyboard.
    fresh: bool,
    /// The keys moved the selection, so the grid follows.
    follow: bool,
    offset: f32,
    height: f32,
    /// The sign whose tones are shown.
    tones: Option<&'static str>,
    said: Option<&'static str>,
    /// When the panel closes by itself.
    close: Option<Instant>,
}

#[derive(Default)]
struct Kept {
    view: View,
    used: Used,
    picture: Picture,
}

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

fn kept() -> MutexGuard<'static, Option<Kept>> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn path() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join("emoji.json"))
}

/// A new opening starts with an empty search at the top.
pub fn opened() {
    let mut kept = kept();
    let kept = kept.get_or_insert_default();
    kept.view = View {
        fresh: true,
        ..View::default()
    };
    // A small file, read when the panel is asked for and not while drawing.
    kept.used = path().map_or_else(Used::default, |path| Used::load(&path));
}

/// Escape: what was typed or opened goes first. False closes the panel.
pub fn back() -> bool {
    let mut kept = kept();
    let Some(view) = kept.as_mut().map(|kept| &mut kept.view) else {
        return false;
    };
    view.fresh = true;
    if view.tones.take().is_some() {
        return true;
    }
    let typed = !view.query.is_empty();
    view.query.clear();
    view.selected = 0;
    typed
}

fn save(used: &Used) {
    static TURN: Mutex<()> = Mutex::new(());
    let used = used.clone();
    thread::spawn(move || {
        let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(path) = path()
            && let Err(error) = used.save(&path)
        {
            crate::log(&format!("The signs used last were not saved: {error}"));
        }
    });
}

/// Empties "Used last" and keeps the tone.
pub fn clear_used() {
    let mut kept = kept();
    let kept = kept.get_or_insert_default();
    let mut used = path().map_or_else(Used::default, |path| Used::load(&path));
    used.signs.clear();
    kept.used = used.clone();
    save(&used);
}

/// Behind all our own fonts, so it only draws what they cannot.
fn add_letters(ctx: &egui::Context, data: Vec<u8>, index: u32) {
    let mut font = egui::FontData::from_owned(data);
    font.index = index;
    let family = egui::epaint::text::InsertFontFamily {
        family: egui::FontFamily::Proportional,
        priority: egui::epaint::text::FontPriority::Lowest,
    };
    let insert = egui::epaint::text::FontInsert::new("system signs", font, vec![family]);
    ctx.add_font(insert);
    ctx.request_repaint();
}

impl Picture {
    /// Takes what the loader has done since the last frame.
    fn take(&mut self, ctx: &egui::Context) {
        let cell = (PICTURE * ctx.pixels_per_point()).round().clamp(24.0, 72.0) as usize;
        if self.atlas.as_ref().is_none_or(|atlas| atlas.cell != cell) {
            self.atlas = Some(Atlas::new(cell));
            self.asked.clear();
            self.ready.clear();
        }
        let loader = self
            .loader
            .get_or_insert_with(|| Pictures::start(ctx.clone()));
        let texture = self.texture.get_or_insert_with(|| {
            let empty = ColorImage::filled([SIDE, SIDE], Color32::TRANSPARENT);
            ctx.load_texture("emoji", empty, TextureOptions::LINEAR)
        });
        // A new font comes into use with the next frame, so what was asked
        // before is asked again.
        if ctx.cumulative_frame_nr().saturating_sub(self.since) < 3 {
            self.plain.clear();
        }
        let Some(atlas) = &mut self.atlas else { return };
        atlas.next_frame();
        while let Some(reply) = loader.next() {
            match reply {
                Reply::Drawable(signs) => self.drawable = Some(signs),
                Reply::Letters(data, index) => {
                    add_letters(ctx, data, index);
                    self.since = ctx.cumulative_frame_nr();
                    self.plain.clear();
                }
                Reply::Picture(sign, image) => {
                    if image.width() == cell
                        && let Some(slot) = atlas.place(sign)
                    {
                        texture.set_partial(atlas.corner(slot), image, TextureOptions::LINEAR);
                        self.ready.insert(sign);
                    }
                    self.asked.remove(sign);
                }
            }
        }
    }

    fn color(&self) -> bool {
        !matches!(self.drawable, Some(None))
    }

    /// Whether this entry can be shown at all.
    fn shows(&mut self, ui: &Ui, entry: &'static Entry) -> bool {
        if entry.emoji && self.color() {
            let drawable = self.drawable.as_ref().and_then(Option::as_ref);
            return drawable.is_none_or(|signs| signs.contains(entry.sign));
        }
        self.has_letters(ui, entry.sign)
    }

    /// The font of the panel has one glyph for this.
    fn has_letters(&mut self, ui: &Ui, sign: &'static str) -> bool {
        *self.plain.entry(sign).or_insert_with(|| {
            let letters = sign.replace('\u{fe0f}', "");
            letters.chars().count() == 1
                && ui.fonts_mut(|fonts| fonts.has_glyphs(&FontId::proportional(20.0), &letters))
        })
    }

    /// Draws the sign, or leaves the place empty until its picture is there.
    fn draw(&mut self, ui: &Ui, sign: &'static str, emoji: bool, place: Rect) {
        if !emoji || !self.color() {
            let palette = wiz_ui::palette(ui.ctx());
            let text = sign.replace('\u{fe0f}', "");
            ui.painter().text(
                place.center(),
                egui::Align2::CENTER_CENTER,
                text,
                FontId::proportional(PICTURE * 0.75),
                palette.text,
            );
            return;
        }
        let (Some(atlas), Some(texture), Some(loader)) =
            (&mut self.atlas, &self.texture, &self.loader)
        else {
            return;
        };
        match atlas.find(sign).filter(|_| self.ready.contains(sign)) {
            Some(slot) => {
                let [x, y] = atlas.corner(slot).map(|side| side as f32 / SIDE as f32);
                let side = atlas.cell as f32 / SIDE as f32;
                let uv = Rect::from_min_size(pos2(x, y), vec2(side, side));
                let picture = Rect::from_center_size(place.center(), vec2(PICTURE, PICTURE));
                ui.painter()
                    .image(texture.id(), picture, uv, Color32::WHITE);
            }
            None => {
                if self.asked.insert(sign) {
                    self.ready.remove(sign);
                    loader.ask(sign, atlas.cell);
                }
            }
        }
    }
}

struct Choice {
    entry: &'static Entry,
    keep: bool,
}

pub fn show(ui: &mut Ui, origin: Option<(isize, u32)>, window: isize) -> Option<Action> {
    let palette = wiz_ui::palette(ui.ctx());
    let surface = ui.max_rect();
    crate::depth::panel(ui.painter(), surface, 11.0, palette.panel, palette.line);
    let mut kept = kept();
    let kept = kept.get_or_insert_default();
    kept.picture.take(ui.ctx());
    let inner = surface.shrink(INSET);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    ui.set_clip_rect(surface);
    let ui = &mut ui;
    ui.set_width(inner.width());
    let view = &mut kept.view;
    let recent = !kept.used.signs.is_empty();
    let tab = match view.tab {
        Some(RECENT) | None if recent => RECENT,
        Some(RECENT) | None => 0,
        Some(tab) => tab,
    };
    ui.horizontal(|ui| {
        ui.set_min_height(32.0);
        ui.heading("Emoji and symbols");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let clear = Button::secondary(Icon::Trash, "Clear used last");
            if tab == RECENT && view.query.is_empty() && ui.add(clear).clicked() {
                kept.used.signs.clear();
                save(&kept.used);
                view.selected = 0;
                view.fresh = true;
            }
        });
    });
    ui.add_space(8.0);
    if let Some(sentence) = view.said {
        ui.colored_label(palette.accent, sentence);
    } else if !kept.picture.color() {
        ui.colored_label(palette.accent, PLAIN_ONLY);
    }
    let columns = (ui.available_width() / CELL).floor().max(1.0) as usize;
    let field = Id::new("emoji search");
    let keys = keys(ui, field);
    let typed = wiz_ui::text_edit(ui, &mut view.query)
        .id(field)
        .hint_text("Search by name")
        .desired_width(f32::INFINITY)
        .show(ui)
        .response;
    typed.widget_info(|| {
        WidgetInfo::labeled(WidgetType::TextEdit, true, "Search emoji and symbols")
    });
    if std::mem::take(&mut view.fresh) {
        typed.request_focus();
    }
    if typed.changed() {
        view.selected = 0;
        view.offset = 0.0;
        view.follow = true;
        view.tones = None;
    }
    ui.add_space(6.0);
    tabs(ui, &mut kept.picture, view, tab);
    ui.add_space(6.0);
    let found: Vec<&'static Entry> = if !view.query.trim().is_empty() {
        list::search(&view.query)
    } else if tab == RECENT {
        let signs = kept.used.signs.iter();
        signs.filter_map(|sign| list::entry(sign)).collect()
    } else {
        list::ALL
            .iter()
            .filter(|entry| entry.group == tab)
            .collect()
    };
    let found: Vec<&'static Entry> = found
        .into_iter()
        .filter(|entry| kept.picture.shows(ui, entry))
        .collect();
    let moved = step(view.selected, keys.step, columns, found.len());
    view.follow |= moved != view.selected;
    view.selected = moved;
    let mut choice = None;
    if keys.choose
        && let Some(entry) = found.get(view.selected).copied()
    {
        choice = Some(Choice {
            entry,
            keep: keys.keep,
        });
    }
    let room = ui.available_height() - CELL - 4.0;
    if found.is_empty() {
        let sentence = if view.query.is_empty() {
            "Nothing here yet."
        } else {
            "Nothing matches."
        };
        ui.allocate_ui(vec2(inner.width(), room), |ui| {
            ui.set_min_height(room);
            ui.add_space(64.0);
            ui.vertical_centered(|ui| ui.label(sentence));
        });
    } else {
        let clicked = grid(
            ui,
            &found,
            columns,
            room,
            view,
            &mut kept.picture,
            kept.used.tone,
        );
        choice = clicked.or(choice);
    }
    ui.add_space(4.0);
    let picked = bottom(ui, &found, view, &mut kept.picture, &kept.used);
    if let Some((tone, entry, keep)) = picked {
        kept.used.tone = tone;
        view.tones = None;
        choice = Some(Choice { entry, keep });
    }
    let close = choice.and_then(|choice| insert(choice, kept, origin, window));
    let view = &mut kept.view;
    close.or_else(|| {
        let left = view.close?.saturating_duration_since(Instant::now());
        if left.is_zero() {
            view.close = None;
            return Some(Action::Dismiss);
        }
        ui.ctx().request_repaint_after(left);
        None
    })
}

fn insert(
    choice: Choice,
    kept: &mut Kept,
    origin: Option<(isize, u32)>,
    window: isize,
) -> Option<Action> {
    let view = &mut kept.view;
    view.fresh = true;
    view.said = None;
    view.tones = None;
    let sign = if choice.entry.emoji {
        list::toned(choice.entry.sign, kept.used.tone)
    } else {
        choice.entry.sign
    };
    let sent = native::insert(sign, origin, window, choice.keep);
    if sent.is_ok() {
        kept.used.add(choice.entry.sign);
        save(&kept.used);
    }
    match sent {
        Ok(Sent::Typed) => (!choice.keep).then_some(Action::Dismiss),
        Ok(Sent::Copied) => {
            view.said = Some("Copied. Paste it with Ctrl+V.");
            view.close = (!choice.keep).then(|| Instant::now() + COPIED_STAYS);
            None
        }
        Err(sentence) => {
            view.said = Some(sentence);
            None
        }
    }
}

struct Keys {
    step: (isize, isize),
    choose: bool,
    keep: bool,
}

/// Taken before the field sees them, and only while it has the keyboard, so
/// that Enter on a button still presses that button.
fn keys(ui: &Ui, field: Id) -> Keys {
    let typing = ui.memory(|memory| memory.has_focus(field));
    ui.input_mut(|input| {
        // Shift is looked at first, as a plain Enter matches with it too.
        let shift = input.modifiers.shift;
        let keep = shift && typing && input.consume_key(Modifiers::SHIFT, Key::Enter);
        let mut take = |modifiers, key| typing && input.consume_key(modifiers, key);
        let across = isize::from(take(Modifiers::NONE, Key::ArrowRight))
            - isize::from(take(Modifiers::NONE, Key::ArrowLeft));
        let down = isize::from(take(Modifiers::NONE, Key::ArrowDown))
            - isize::from(take(Modifiers::NONE, Key::ArrowUp));
        let choose = keep || take(Modifiers::NONE, Key::Enter);
        Keys {
            step: (across, down),
            choose,
            keep,
        }
    })
}

/// Across runs on into the next row, up and down stay in their column.
fn step(selected: usize, (across, down): (isize, isize), columns: usize, count: usize) -> usize {
    let last = count.saturating_sub(1);
    let selected = selected.min(last).saturating_add_signed(across).min(last);
    let target = selected.checked_add_signed(down * columns as isize);
    match target {
        Some(target) if target <= last => target,
        // Down into a short last row goes to its end.
        Some(_) if down > 0 && selected / columns < last / columns => last,
        _ => selected,
    }
}

fn tabs(ui: &mut Ui, picture: &mut Picture, view: &mut View, chosen: usize) {
    let palette = wiz_ui::palette(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        let recent = std::iter::once((RECENT, "Used last", "🕘"));
        let groups = list::groups()
            .enumerate()
            .map(|(place, (name, sign))| (place, name, sign));
        for (tab, name, sign) in recent.chain(groups) {
            if tab == list::PLAIN {
                ui.end_row();
            }
            let (rect, response) = ui.allocate_exact_size(vec2(TAB, TAB), Sense::click());
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::Button, true, tab == chosen, name)
            });
            let fill = if tab == chosen && view.query.is_empty() {
                palette.active
            } else if response.hovered() || response.has_focus() {
                palette.hover
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect, 6.0, fill);
            if response.has_focus() {
                ui.painter().rect_stroke(
                    rect,
                    6.0,
                    egui::Stroke::new(1.0_f32, palette.accent),
                    egui::StrokeKind::Inside,
                );
            }
            let emoji = list::entry(sign).is_none_or(|entry| entry.emoji);
            picture.draw(ui, sign, emoji, rect.shrink(3.0));
            if response.on_hover_text(name).clicked() {
                view.tab = Some(tab);
                view.query.clear();
                view.selected = 0;
                view.offset = 0.0;
                view.follow = true;
                view.tones = None;
                view.fresh = true;
            }
        }
    });
}

fn grid(
    ui: &mut Ui,
    found: &[&'static Entry],
    columns: usize,
    room: f32,
    view: &mut View,
    picture: &mut Picture,
    tone: u8,
) -> Option<Choice> {
    let palette = wiz_ui::palette(ui.ctx());
    let mut choice = None;
    let mut area = egui::ScrollArea::vertical()
        .max_height(room)
        .min_scrolled_height(room)
        .auto_shrink([false, false])
        .animated(false);
    if std::mem::take(&mut view.follow) {
        let top = (view.selected / columns) as f32 * CELL;
        let offset = view
            .offset
            .min(top)
            .max(top + CELL - room.min(view.height.max(room)));
        area = area.vertical_scroll_offset(offset.max(0.0));
    }
    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
    let rows = found.len().div_ceil(columns);
    let shown = area.show_rows(ui, CELL, rows, |ui, rows| {
        for row in rows {
            ui.horizontal(|ui| {
                let from = row * columns;
                for (place, entry) in found.iter().enumerate().skip(from).take(columns) {
                    let sign = if entry.emoji {
                        list::toned(entry.sign, tone)
                    } else {
                        entry.sign
                    };
                    let (rect, response) = ui.allocate_exact_size(vec2(CELL, CELL), Sense::click());
                    response
                        .widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, entry.name));
                    if place == view.selected {
                        ui.painter().rect_filled(rect, 6.0, palette.active);
                    } else if response.hovered() || response.has_focus() {
                        ui.painter().rect_filled(rect, 6.0, palette.hover);
                    }
                    picture.draw(ui, sign, entry.emoji, rect);
                    let held = response.is_pointer_button_down_on()
                        && ui.input(|input| {
                            let since = input.pointer.press_start_time();
                            since.is_some_and(|since| input.time - since >= LONG_PRESS)
                        });
                    if response.is_pointer_button_down_on() && !held {
                        ui.ctx()
                            .request_repaint_after(Duration::from_secs_f64(LONG_PRESS));
                    }
                    let tones = entry.emoji && list::has_tones(entry.sign);
                    if tones && (response.secondary_clicked() || response.long_touched() || held) {
                        view.tones = Some(entry.sign);
                        view.selected = place;
                        view.fresh = true;
                    } else if response.clicked() && view.tones != Some(entry.sign) {
                        view.selected = place;
                        let keep = ui.input(|input| input.modifiers.shift);
                        choice = Some(Choice { entry, keep });
                    }
                    response.on_hover_text(entry.name);
                }
            });
        }
    });
    view.offset = shown.state.offset.y;
    view.height = shown.inner_rect.height();
    choice
}

/// The tones of a person or hand, or else the name of what is selected.
fn bottom(
    ui: &mut Ui,
    found: &[&'static Entry],
    view: &View,
    picture: &mut Picture,
    used: &Used,
) -> Option<(u8, &'static Entry, bool)> {
    let palette = wiz_ui::palette(ui.ctx());
    let Some(entry) = view.tones.and_then(list::entry) else {
        if let Some(entry) = found.get(view.selected) {
            ui.add_space(8.0);
            ui.weak(entry.name);
        }
        return None;
    };
    let mut picked = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
        ui.weak("Skin tone");
        for (tone, kind) in (0u8..).zip(list::TONES) {
            let sign = list::toned(entry.sign, tone);
            let (rect, response) = ui.allocate_exact_size(vec2(CELL, CELL), Sense::click());
            response.widget_info(|| {
                let name = format!("{} {kind:?}", entry.name);
                WidgetInfo::selected(WidgetType::Button, true, tone == used.tone, name)
            });
            let fill = if tone == used.tone {
                palette.active
            } else if response.hovered() || response.has_focus() {
                palette.hover
            } else {
                palette.surface
            };
            ui.painter().rect_filled(rect, 6.0, fill);
            picture.draw(ui, sign, true, rect);
            if response.clicked() {
                picked = Some((tone, entry, ui.input(|input| input.modifiers.shift)));
            }
        }
    });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_stay_in_the_grid() {
        assert_eq!(step(0, (-1, 0), 9, 20), 0);
        assert_eq!(step(8, (1, 0), 9, 20), 9);
        assert_eq!(step(0, (0, -1), 9, 20), 0);
        assert_eq!(step(3, (0, 1), 9, 20), 12);
        assert_eq!(step(14, (0, 1), 9, 20), 19);
        assert_eq!(step(19, (0, 1), 9, 20), 19);
        assert_eq!(step(99, (0, 0), 9, 20), 19);
        assert_eq!(step(0, (1, 1), 9, 0), 0);
    }
}
