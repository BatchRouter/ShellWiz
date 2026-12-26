//! The drawing of the desktop icons alone: how large they are, in what order
//! and whether files of one kind lie in a stack.
use super::*;
use crate::model::{IconSize, IconSort};

/// Made-up files: kind, age and size, each from the least to the most.
const FILES: [(usize, u8, u8); 6] = [
    (1, 4, 2),
    (0, 1, 5),
    (2, 5, 1),
    (1, 0, 4),
    (0, 3, 3),
    (2, 2, 6),
];

/// Where each file of `FILES` stands, first to last.
fn order(sort: IconSort) -> [usize; 6] {
    let mut order = [0, 1, 2, 3, 4, 5];
    match sort {
        IconSort::ByHand | IconSort::Name => {}
        IconSort::Kind => order.sort_by_key(|at| FILES[*at].0),
        IconSort::Changed => order.sort_by_key(|at| FILES[*at].1),
        IconSort::Size => order.sort_by_key(|at| std::cmp::Reverse(FILES[*at].2)),
    }
    order
}

impl Pen<'_> {
    pub(super) fn icons(&self, look: &Appearance) {
        let side = match look.icon_size {
            IconSize::Small => 13.0,
            IconSize::Normal => 18.0,
            IconSize::Large => 26.0,
        };
        let step = vec2(side + 14.0, side + 14.0);
        let rows = ((SCREEN.y - 10.0) / step.y).floor().max(1.0) as usize;
        let place = |at: usize| {
            let (column, row) = ((at / rows) as f32, (at % rows) as f32);
            (12.0 + column * step.x, 8.0 + row * step.y)
        };
        if look.icon_stacks {
            for kind in 0..3 {
                let (x, y) = place(kind);
                for behind in [6.0, 3.0, 0.0] {
                    self.file((x + behind, y - behind * 0.5, side), kind);
                }
            }
            return;
        }
        let by_hand = look.icon_sort == IconSort::ByHand;
        for (at, file) in order(look.icon_sort).into_iter().enumerate() {
            let (mut x, mut y) = place(at);
            if by_hand {
                // Spread over the screen, as somebody left them.
                (x, y) = [
                    (12.0, 8.0),
                    (112.0, 10.0),
                    (44.0, 50.0),
                    (132.0, 56.0),
                    (14.0, 62.0),
                    (80.0, 24.0),
                ][at];
            }
            let (kind, age, size) = FILES[file];
            self.file((x, y, side), kind);
            // The name, the age and the size, as far as the order is about them.
            let line = match look.icon_sort {
                IconSort::Size => side * f32::from(size) / 6.0,
                IconSort::Changed => side * f32::from(6 - age) / 6.0,
                _ => side,
            };
            self.line_of_text(x, y + side + 3.0, line, self.colors.muted);
            if look.icon_sort == IconSort::Name {
                let letter = char::from(b'A' + at as u8).to_string();
                let font = fonts::font(
                    self.painter.ctx(),
                    side * 0.6 * self.scale(),
                    fonts::HEADING,
                );
                let middle = self.at(x + side * 0.5, y + side * 0.5);
                self.painter
                    .text(middle, Align2::CENTER_CENTER, letter, font, self.colors.bg);
            }
        }
    }

    fn file(&self, (x, y, side): (f32, f32, f32), kind: usize) {
        self.fill((x, y, side, side), 3.0, self.app(kind));
        let line = Stroke::new(1.0_f32, self.colors.bg);
        let radius = CornerRadius::same((3.0 * self.scale()).round() as u8);
        self.painter.rect_stroke(
            self.rect(x, y, side, side),
            radius,
            line,
            StrokeKind::Inside,
        );
    }
}

/// One choice: a picture of the desktop with it, and its name under it. True
/// when it was picked.
pub fn choice(ui: &mut Ui, look: &Appearance, picked: bool, label: &str, width: f32) -> bool {
    ui.vertical(|ui| {
        let size = vec2(width, width * SCREEN.y / SCREEN.x);
        let (place, picture) = ui.allocate_exact_size(size, egui::Sense::click());
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(place));
        paint(&painter, place, look, Part::Icons);
        let colors = wiz_ui::palette(ui.ctx());
        let line = if picked { colors.accent } else { colors.line };
        ui.painter()
            .rect_stroke(place, 4.0, Stroke::new(1.0_f32, line), StrokeKind::Outside);
        picture.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, picked, label)
        });
        let mut now = picked;
        let radio = wiz_ui::radio_value(ui, &mut now, true, label);
        !picked && (radio.clicked() || picture.clicked())
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_order_has_its_own_picture() {
        assert_eq!(order(IconSort::Name), [0, 1, 2, 3, 4, 5]);
        assert_eq!(order(IconSort::Kind), [1, 4, 0, 3, 2, 5]);
        assert_eq!(order(IconSort::Changed), [3, 1, 5, 4, 0, 2]);
        assert_eq!(order(IconSort::Size), [5, 1, 3, 4, 0, 2]);
    }
}
