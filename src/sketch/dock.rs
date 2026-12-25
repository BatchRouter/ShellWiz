//! The drawing of the taskbar at its edge of the screen.
use super::{Appearance, Part, Pen, SCREEN};
use crate::bar_edge::Dock;
use eframe::egui::{CornerRadius, Stroke, StrokeKind};

/// How long a floating bar is drawn.
const FLOATING: f32 = 58.0;
const BAR: f32 = 13.0;

impl Pen<'_> {
    pub(super) fn dock(&self, look: &Appearance) {
        let dock = Dock::of(look);
        let screen = self.rect(0.0, 0.0, SCREEN.x, SCREEN.y);
        let whole = if dock.vertical() { SCREEN.y } else { SCREEN.x };
        let length = if dock.floating { FLOATING } else { whole };
        let gap = if dock.floating { 3.0 } else { 0.0 };
        let band = dock.band(screen, (BAR + gap) * self.scale());
        let mut bar = dock.part(
            band,
            dock.start(band) + (whole - length) * 0.5 * self.scale(),
            length * self.scale(),
            0.0,
            BAR * self.scale(),
        );
        bar = bar.translate(-dock.out() * gap * 0.5 * self.scale());
        let round = if dock.floating { 4.0 } else { 0.0 };
        let round = CornerRadius::same((round * self.scale()).round() as u8);
        let line = Stroke::new(1.0_f32, self.ink(Part::Dock));
        self.painter
            .rect(bar, round, self.colors.bg, line, StrokeKind::Inside);
        // The apps, in the middle of the bar.
        let side = 7.0 * self.scale();
        let middle = dock.along(bar.center());
        for place in -1..=1 {
            let at = middle + place as f32 * 11.0 * self.scale() - side * 0.5;
            let icon = dock.part(bar, at, side, 0.0, side);
            self.painter
                .rect_filled(icon, 1.5 * self.scale(), self.ink(Part::Dock));
        }
    }
}
