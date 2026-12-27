//! The keys, drawn and followed. This knows nothing about the taskbar or its
//! panels, so that a lock screen can use it as well.

use super::{
    layout::{Key, Kind, Layout, Modifier, rows},
    press::{Presses, Send, Stays},
};
use eframe::egui::{
    Align2, CornerRadius, Painter, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    WidgetType, pos2, vec2,
};
use wiz_ui::{Palette, fonts};

const GAP: f32 = 5.;

#[derive(Default)]
pub struct Keyboard {
    pub presses: Presses,
    /// What was held for the key that repeats.
    repeated: Vec<Modifier>,
}

#[derive(Default)]
pub struct Outcome {
    pub send: Vec<Send>,
    pub hide: bool,
}

/// Each key with its place in `area`.
pub fn places(area: Rect, layout: &Layout) -> Vec<(Key, Rect)> {
    let rows = rows(layout);
    let height = (area.height() - GAP * (rows.len() - 1) as f32) / rows.len() as f32;
    let mut all = Vec::new();
    for (number, row) in rows.iter().enumerate() {
        let units: f32 = row.iter().map(|key| key.width).sum();
        let unit = (area.width() - GAP * (row.len() - 1) as f32) / units;
        let top = area.top() + number as f32 * (height + GAP);
        let mut left = area.left();
        for key in row {
            let size = vec2(unit * key.width, height);
            all.push((*key, Rect::from_min_size(pos2(left, top), size)));
            left += size.x + GAP;
        }
    }
    all
}

/// Where the accents of a key are, above it, or below for the top row.
pub fn accent_places(area: Rect, key: Rect, count: usize) -> Vec<Rect> {
    let width = key.width().min(56.);
    let all = width * count as f32;
    let left =
        (key.center().x - all / 2.).clamp(area.left(), (area.right() - all).max(area.left()));
    let above = key.top() - key.height() - GAP;
    let top = if above < area.top() {
        key.bottom() + GAP
    } else {
        above
    };
    (0..count)
        .map(|index| {
            let min = pos2(left + index as f32 * width, top);
            Rect::from_min_size(min, vec2(width, key.height()))
        })
        .collect()
}

impl Keyboard {
    pub fn show(&mut self, ui: &mut Ui, area: Rect, layout: &Layout) -> Outcome {
        let mut out = Outcome::default();
        let places = places(area, layout);
        ui.interact(area, ui.id().with("screen keys"), Sense::click_and_drag());
        let (pressed, released, at, now) = ui.input(|input| {
            let pointer = &input.pointer;
            let at = pointer.interact_pos();
            (
                pointer.primary_pressed(),
                pointer.primary_released(),
                at,
                input.time,
            )
        });
        let under = at.and_then(|at| places.iter().find(|(_, rect)| rect.contains(at)));
        if pressed && let Some((key, _)) = under {
            let held = |m: &Modifier| self.presses.stays(*m) != Stays::Up;
            self.repeated = super::layout::MODIFIERS.into_iter().filter(held).collect();
            out.hide = key.kind == Kind::Hide;
            out.send.extend(self.presses.press(*key, layout, now));
        }
        if released {
            let chosen = at.and_then(|at| self.accent_at(area, &places, at));
            out.send.extend(self.presses.release(chosen));
        }
        let (again, later) = self.presses.tick(now, &self.repeated);
        out.send.extend(again);
        if let Some(later) = later {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(later));
        }
        self.paint(ui, area, layout, &places, at);
        out
    }

    fn accent_at(&self, area: Rect, places: &[(Key, Rect)], at: Pos2) -> Option<usize> {
        let (key, accents) = self.presses.offered()?;
        let (_, rect) = places.iter().find(|(own, _)| *own == key)?;
        let offered = accent_places(area, *rect, accents.len());
        offered.iter().position(|place| place.contains(at))
    }

    fn paint(
        &self,
        ui: &mut Ui,
        area: Rect,
        layout: &Layout,
        places: &[(Key, Rect)],
        at: Option<Pos2>,
    ) {
        let colors = wiz_ui::palette(ui.ctx());
        let shift = self.presses.stays(Modifier::Shift) != Stays::Up;
        let third = self.presses.stays(Modifier::AltGr) != Stays::Up;
        let level = usize::from(shift) + 2 * usize::from(third);
        for (key, rect) in places {
            let held = match key.kind {
                Kind::Held(modifier) => self.presses.stays(modifier),
                _ => Stays::Up,
            };
            let down = self.presses.down() == Some(*key);
            let name = match key.kind {
                Kind::Sign => {
                    let marks = layout.marks(key.code);
                    let sign = marks[level].or(marks[level % 2]).or(marks[0]);
                    sign.map_or_else(String::new, String::from)
                }
                Kind::Named(name) => name.to_owned(),
                Kind::Held(modifier) => named(modifier).to_owned(),
                Kind::Hide => "Hide".to_owned(),
            };
            let spoken = if key.code == 57 { "Space" } else { &name };
            let id = ui.id().with((key.code, rect.left() as i32));
            let seen = ui.interact(*rect, id, Sense::hover());
            seen.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, spoken));
            paint_key(ui.painter(), &colors, *rect, held, down);
            let size = if name.chars().count() == 1 { 20. } else { 14. };
            let font = fonts::font(ui.ctx(), size, fonts::LABEL);
            let text = if held == Stays::Up {
                colors.text
            } else {
                colors.ink
            };
            let shown = if key.code == 57 { "" } else { &name };
            ui.painter()
                .text(rect.center(), Align2::CENTER_CENTER, shown, font, text);
        }
        self.paint_accents(ui, area, places, at);
    }

    fn paint_accents(&self, ui: &mut Ui, area: Rect, places: &[(Key, Rect)], at: Option<Pos2>) {
        let Some((key, accents)) = self.presses.offered() else {
            return;
        };
        let Some((_, rect)) = places.iter().find(|(own, _)| *own == key) else {
            return;
        };
        let colors = wiz_ui::palette(ui.ctx());
        let font = fonts::font(ui.ctx(), 20., fonts::LABEL);
        for (place, accent) in accent_places(area, *rect, accents.len())
            .iter()
            .zip(accents)
        {
            let over = at.is_some_and(|at| place.contains(at));
            let held = if over { Stays::Locked } else { Stays::Up };
            paint_key(ui.painter(), &colors, *place, held, false);
            let text = if over { colors.ink } else { colors.text };
            ui.painter().text(
                place.center(),
                Align2::CENTER_CENTER,
                accent,
                font.clone(),
                text,
            );
        }
    }
}

const fn named(modifier: Modifier) -> &'static str {
    match modifier {
        Modifier::Shift => "Shift",
        Modifier::Ctrl => "Ctrl",
        Modifier::Alt => "Alt",
        Modifier::Super => "Super",
        Modifier::AltGr => "AltGr",
    }
}

fn paint_key(painter: &Painter, colors: &Palette, rect: Rect, held: Stays, down: bool) {
    let fill = match held {
        Stays::Up if down => colors.line,
        Stays::Up => colors.surface,
        Stays::Once | Stays::Locked => colors.accent,
    };
    let round = CornerRadius::same(6);
    let line = Stroke::new(1_f32, colors.line);
    painter.rect(rect, round, fill, line, StrokeKind::Inside);
    // A locked key has a mark, so that it differs from one for one key.
    if held == Stays::Locked && rect.width() > 40. {
        let from = pos2(rect.center().x - 9., rect.bottom() - 6.);
        painter.line_segment([from, from + vec2(18., 0.)], Stroke::new(2_f32, colors.ink));
    }
}
