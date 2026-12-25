//! The drawings for peeking and for the taskbars of two displays.
use super::{Appearance, Part, Pen, SCREEN};
use eframe::egui::{Stroke, StrokeKind};
use wiz_ui::palette::blend;

impl Pen<'_> {
    /// Three windows and a preview over the bar. With peeking, only the window
    /// of the preview stays, and the others are outlines.
    pub(super) fn peek(&self, look: &Appearance) {
        let others = [(12.0, 10.0, 62.0, 40.0), (92.0, 18.0, 56.0, 42.0)];
        for place in others {
            if look.peek {
                let area = self.rect(place.0, place.1, place.2, place.3);
                let line = Stroke::new(1.0_f32, self.colors.muted);
                self.painter
                    .rect_stroke(area, 2.0, line, StrokeKind::Inside);
            } else {
                self.card(place, 3.0, Part::Row);
                self.line_of_text(place.0 + 5.0, place.1 + 5.0, 22.0, self.colors.muted);
            }
        }
        let shown = if look.peek { Part::Peek } else { Part::Row };
        self.card((44.0, 24.0, 64.0, 42.0), 3.0, shown);
        self.line_of_text(49.0, 29.0, 24.0, self.ink(Part::Peek));
        self.fill((0.0, 83.0, SCREEN.x, 13.0), 0.0, self.colors.bg);
        self.card((66.0, 66.0, 28.0, 15.0), 2.0, Part::Peek);
        for x in [68.0, 79.0] {
            self.fill((x, 86.0, 7.0, 7.0), 1.5, self.ink(Part::Peek));
        }
    }

    /// Two displays, each with a window in its color and a taskbar.
    pub(super) fn displays(&self, look: &Appearance) {
        let apps = [
            self.colors.accent,
            blend(self.colors.accent, self.colors.text, 0.6),
        ];
        for (side, x) in [4.0, 84.0].into_iter().enumerate() {
            self.card((x, 16.0, 72.0, 54.0), 3.0, Part::Row);
            self.fill((x + 8.0, 24.0, 40.0, 26.0), 2.0, apps[side]);
            self.fill((x, 58.0, 72.0, 12.0), 0.0, self.colors.bg);
            let own = [apps[side]];
            let buttons: &[_] = if look.bar_own_windows { &own } else { &apps };
            let width = buttons.len() as f32 * 11.0 - 3.0;
            for (index, color) in buttons.iter().enumerate() {
                let left = x + 36.0 - width * 0.5 + index as f32 * 11.0;
                self.fill((left, 60.0, 8.0, 8.0), 1.5, *color);
            }
            self.fill((x + 28.0, 72.0, 16.0, 3.0), 1.0, self.colors.muted);
        }
    }
}
