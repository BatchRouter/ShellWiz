//! What the lock screen looks like.
use egui::{Align2, Color32, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

const FIELD: egui::Vec2 = vec2(300.0, 44.0);
const DOT: f32 = 4.0;
const DOT_STEP: f32 = 14.0;
const WRONG: Color32 = Color32::from_rgb(255, 174, 160);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Mood {
    /// Waits for the person.
    #[default]
    Ready,
    Checking,
    /// Says what went wrong with the last try.
    Wrong(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Face {
    pub time: String,
    pub date: String,
    pub name: String,
    pub letters: usize,
    /// The typed text, only for questions whose answer is no secret.
    pub open: Option<String>,
    pub mood: Mood,
    /// What the empty field asks for.
    pub ask: String,
    /// Something to do, such as touching a key.
    pub note: String,
    pub caps: bool,
    /// The keyboard language, when there are several.
    pub layout: String,
}

impl Face {
    pub fn show(&self, ui: &mut Ui) {
        let palette = wiz_ui::palette(ui.ctx());
        let area = ui.ctx().content_rect();
        let font = |size, weight| wiz_ui::fonts::font(ui.ctx(), size, weight);
        let middle = area.center().x;
        let line = |y: f32, text: &str, font: FontId, color: Color32| {
            // A long text gets smaller instead of leaving the screen.
            let mut font = font;
            let width = |font: &FontId| {
                let galley = ui
                    .painter()
                    .layout_no_wrap(text.to_owned(), font.clone(), color);
                galley.size().x
            };
            let most = (area.width() - 32.0).max(1.0);
            let wide = width(&font);
            if wide > most {
                font.size *= most / wide;
            }
            ui.painter()
                .text(pos2(middle, y), Align2::CENTER_CENTER, text, font, color);
        };
        let top = area.top() + area.height() * 0.28;
        line(top, &self.time, font(84.0, 650.0), palette.text);
        line(top + 62.0, &self.date, font(19.0, 450.0), palette.muted);

        let y = area.top() + area.height() * 0.62;
        line(y - 50.0, &self.name, font(19.0, 600.0), palette.text);
        let size = vec2(FIELD.x.min(area.width() - 32.0), FIELD.y);
        let field = Rect::from_center_size(pos2(middle, y), size);
        self.field(ui, field);

        let (text, color) = match &self.mood {
            Mood::Wrong(text) => (text.as_str(), WRONG),
            Mood::Checking => ("Checking", palette.muted),
            Mood::Ready => (self.note.as_str(), palette.text),
        };
        line(y + 44.0, text, font(14.0, 450.0), color);
        if self.caps {
            let text = "Caps Lock is on";
            line(y + 68.0, text, font(14.0, 450.0), palette.text);
        }
        if !self.layout.is_empty() {
            let at = area.right_bottom() - vec2(24.0, 22.0);
            let font = font(14.0, 600.0);
            ui.painter()
                .text(at, Align2::RIGHT_BOTTOM, &self.layout, font, palette.muted);
        }
    }

    fn field(&self, ui: &Ui, field: Rect) {
        let palette = wiz_ui::palette(ui.ctx());
        let painter = ui.painter().with_clip_rect(field);
        let line = match self.mood {
            Mood::Wrong(_) => WRONG,
            Mood::Checking => palette.line,
            Mood::Ready => palette.accent,
        };
        painter.rect(
            field,
            10,
            palette.surface,
            Stroke::new(1.5_f32, line),
            StrokeKind::Inside,
        );
        let font = wiz_ui::fonts::font(ui.ctx(), 15.0, 450.0);
        if self.letters == 0 {
            let at = field.center();
            painter.text(at, Align2::CENTER_CENTER, &self.ask, font, palette.muted);
        } else if let Some(open) = &self.open {
            let at = field.center();
            painter.text(at, Align2::CENTER_CENTER, open, font, palette.text);
        } else {
            for at in dots(self.letters, field) {
                painter.circle_filled(at, DOT, palette.text);
            }
        }
    }
}

/// A place for each letter. The row stops growing when the field is full, so
/// it says no more than that a long password was typed.
fn dots(letters: usize, field: Rect) -> impl Iterator<Item = Pos2> {
    let most = ((field.width() - 32.0) / DOT_STEP).max(1.0) as usize;
    let count = letters.min(most);
    let first = field.center().x - (count.saturating_sub(1)) as f32 * DOT_STEP / 2.0;
    (0..count).map(move |index| pos2(first + index as f32 * DOT_STEP, field.center().y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_stay_in_the_field() {
        let field = Rect::from_min_size(pos2(100.0, 50.0), FIELD);
        for letters in [0, 1, 8, 19, 500] {
            let all: Vec<_> = dots(letters, field).collect();
            assert!(all.iter().all(|at| field.shrink(8.0).contains(*at)));
            assert_eq!(all.len(), letters.min(19), "{letters}");
        }
    }
}
