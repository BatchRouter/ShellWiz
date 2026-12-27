//! Drawings for choices that the system keeps: how the background picture
//! fits, where title bar buttons are, where windows open and how they switch.
use super::{Ground, Part, Pen, SCREEN, bar_height};
use eframe::egui::{
    Color32, CornerRadius, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2, vec2,
};
use wiz_ui::palette::blend;

/// What a choice is about. Its values are the ones that the system stores.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Fit,
    Buttons,
    Placement,
    Switcher,
}

type Place = (f32, f32, f32, f32);

impl Scene {
    /// Draws what `value` does. It covers all of `place`.
    pub fn paint(self, painter: &Painter, place: Rect, value: &str) {
        let size = (place.size() / SCREEN).max_elem() * SCREEN;
        let pen = Pen {
            painter,
            place: Rect::from_center_size(place.center(), size),
            colors: wiz_ui::palette(painter.ctx()),
            part: Part::Row,
        };
        match self {
            Self::Fit => pen.fit(value),
            Self::Buttons => pen.buttons(value),
            Self::Placement => pen.placement(value),
            Self::Switcher => pen.switcher(value),
        }
    }
}

impl Pen<'_> {
    fn fit(&self, value: &str) {
        self.fill((0.0, 0.0, SCREEN.x, SCREEN.y), 0.0, self.colors.bg);
        let whole = self.painter.clip_rect().intersect(self.place);
        match value {
            "scaled" => self.photo(whole, (16.0, 0.0, 128.0, 96.0)),
            "stretched" => self.photo(whole, (0.0, 0.0, 160.0, 96.0)),
            "centered" => self.photo(whole, (44.0, 21.0, 72.0, 54.0)),
            "wallpaper" => {
                for index in 0..9 {
                    let (column, row) = ((index % 3) as f32, (index / 3) as f32);
                    self.photo(whole, (column * 54.0, row * 40.5, 53.0, 39.5));
                }
            }
            "spanned" => {
                for x in [8.0, 83.0] {
                    let display = self.rect(x, 25.0, 69.0, 46.0);
                    self.photo(whole.intersect(display), (8.0, -6.0, 144.0, 108.0));
                    let line = Stroke::new(1.5_f32, self.colors.muted);
                    self.painter
                        .rect_stroke(display, 2, line, StrokeKind::Outside);
                }
            }
            _ => self.photo(whole, (0.0, -12.0, 160.0, 120.0)),
        }
    }

    /// A round sun over two hills, so that stretching and cutting is seen.
    fn photo(&self, visible: Rect, (x, y, width, height): Place) {
        let painter = self.painter.with_clip_rect(visible);
        let place = self.rect(x, y, width, height);
        let at = |x: f32, y: f32| place.min + place.size() * vec2(x, y);
        let accent = self.colors.accent;
        painter.rect_filled(place, 0, blend(self.colors.panel, accent, 0.32));
        let sun = vec2(place.width() * 0.085, place.height() * 0.113);
        painter.add(Shape::ellipse_filled(at(0.68, 0.32), sun, accent));
        let hill = |points: [Pos2; 3], color| {
            painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
        };
        let far = blend(self.colors.bg, accent, 0.5);
        hill([at(0.34, 1.0), at(0.72, 0.52), at(1.0, 1.0)], far);
        let near = blend(self.colors.bg, accent, 0.18);
        hill([at(0.0, 1.0), at(0.33, 0.36), at(0.68, 1.0)], near);
    }

    /// A window with a title bar. The one the choice is about is marked.
    fn window(&self, (x, y, width, height): Place, marked: bool) {
        self.fill((x, y, width, height), 3.0, self.colors.panel);
        let bar = self.rect(x, y, width, 8.0);
        let top = (3.0 * self.scale()).round() as u8;
        let corners = CornerRadius {
            nw: top,
            ne: top,
            sw: 0,
            se: 0,
        };
        let (line, ink) = if marked {
            (
                self.colors.accent,
                blend(self.colors.panel, self.colors.accent, 0.55),
            )
        } else {
            (self.colors.line, self.colors.surface)
        };
        self.painter.rect_filled(bar, corners, ink);
        self.painter.rect_stroke(
            self.rect(x, y, width, height),
            top,
            Stroke::new(if marked { 1.5_f32 } else { 1.0 }, line),
            StrokeKind::Inside,
        );
    }

    /// The upper part of a window from close by. `value` names the buttons on
    /// the left and on the right, with a colon between them.
    fn buttons(&self, value: &str) {
        self.background(Ground::Theme);
        let (x, y, width) = (12.0, 22.0, 136.0);
        self.fill((x, y, width, 90.0), 5.0, self.colors.panel);
        self.fill((x, y, width, 24.0), 5.0, self.colors.bg);
        self.fill((x, y + 14.0, width, 10.0), 0.0, self.colors.bg);
        self.painter.rect_stroke(
            self.rect(x, y, width, 90.0),
            (5.0 * self.scale()).round() as u8,
            Stroke::new(1.0_f32, self.colors.line),
            StrokeKind::Inside,
        );
        for (row, width) in [(0.0, 84.0), (1.0, 108.0), (2.0, 62.0)] {
            self.line_of_text(x + 12.0, y + 36.0 + row * 10.0, width, self.colors.surface);
        }
        let (left, right) = value.split_once(':').unwrap_or(("", value));
        let known =
            |side: &str| -> Vec<Button> { side.split(',').filter_map(Button::named).collect() };
        for (index, button) in known(left).into_iter().enumerate() {
            self.button(x + 13.0 + index as f32 * 17.0, y + 12.0, button);
        }
        for (index, button) in known(right).into_iter().rev().enumerate() {
            self.button(x + width - 13.0 - index as f32 * 17.0, y + 12.0, button);
        }
    }

    fn button(&self, x: f32, y: f32, button: Button) {
        let line = Stroke::new((1.6 * self.scale()).max(1.0), self.colors.accent);
        let (center, reach) = (self.at(x, y), 3.6 * self.scale());
        let from = |x: f32, y: f32| center + vec2(x, y) * reach;
        match button {
            Button::Close => {
                for side in [-1.0, 1.0] {
                    let ends = [from(-1.0, -side), from(1.0, side)];
                    self.painter.line_segment(ends, line);
                }
            }
            Button::Maximize => {
                let square = Rect::from_center_size(center, Vec2::splat(reach * 2.0));
                self.painter
                    .rect_stroke(square, 1, line, StrokeKind::Middle);
            }
            Button::Minimize => {
                self.painter
                    .line_segment([from(-1.0, 0.0), from(1.0, 0.0)], line);
            }
        }
    }

    fn placement(&self, value: &str) {
        self.background(Ground::Theme);
        let bar = bar_height(&crate::model::Appearance::default());
        self.fill((0.0, SCREEN.y - bar, SCREEN.x, bar), 0.0, self.colors.bg);
        self.window((10.0, 10.0, 62.0, 44.0), false);
        match value {
            "center" => self.window((50.0, 22.0, 60.0, 42.0), true),
            "pointer" => {
                self.window((78.0, 26.0, 60.0, 42.0), true);
                self.pointer(108.0, 45.0);
            }
            "manual" => {
                let place = self.rect(80.0, 28.0, 60.0, 42.0);
                let line = Stroke::new(1.5_f32, self.colors.accent);
                let corners = [
                    place.left_top(),
                    place.right_top(),
                    place.right_bottom(),
                    place.left_bottom(),
                    place.left_top(),
                ];
                let dash = 4.0 * self.scale();
                self.painter
                    .extend(Shape::dashed_line(&corners, line, dash, dash * 0.7));
                self.pointer(110.0, 31.0);
            }
            _ => self.window((84.0, 10.0, 62.0, 44.0), true),
        }
    }

    fn pointer(&self, x: f32, y: f32) {
        let points = [(0.0, 0.0), (0.0, 15.0), (4.0, 11.5), (10.5, 10.5)];
        let points = points.map(|(right, down)| self.at(x + right, y + down));
        let line = Stroke::new(1.0_f32, self.colors.bg);
        let [tip, low, middle, side] = points;
        for half in [vec![tip, low, middle], vec![tip, middle, side]] {
            self.painter
                .add(Shape::convex_polygon(half, self.colors.text, Stroke::NONE));
        }
        self.painter.add(Shape::closed_line(points.to_vec(), line));
    }

    fn switcher(&self, value: &str) {
        self.background(Ground::Theme);
        let icons = |y: f32| {
            self.card((38.0, y, 84.0, 24.0), 4.0, Part::Start);
            self.fill((42.0, y + 3.0, 18.0, 18.0), 3.0, self.colors.active);
            for index in 0..4 {
                let place = (45.0 + index as f32 * 19.5, y + 6.0, 12.0, 12.0);
                self.fill(place, 3.0, self.app(index));
            }
        };
        match value {
            "icons+thumbnails" => {
                self.card((14.0, 24.0, 132.0, 46.0), 4.0, Part::Start);
                for index in 0..3 {
                    let x = 19.0 + index as f32 * 42.0;
                    self.window((x, 30.0, 38.0, 26.0), index == 0);
                    self.fill((x + 15.0, 59.0, 8.0, 8.0), 2.0, self.app(index));
                }
            }
            "icons+preview" => {
                self.window((24.0, 8.0, 112.0, 74.0), true);
                icons(36.0);
            }
            "preview" => self.window((24.0, 10.0, 112.0, 74.0), true),
            "coverflow" => {
                for side in [-1.0, 1.0] {
                    for (near, reach) in [(46.0, 58.0), (30.0, 46.0)] {
                        self.leaning(side, near, reach);
                    }
                }
                self.window((46.0, 18.0, 68.0, 54.0), true);
            }
            "timeline" => {
                for index in 0..4 {
                    let step = index as f32;
                    let size = (60.0 + step * 10.0, 40.0 + step * 7.0);
                    let place = (16.0 + step * 13.0, 10.0 + step * 9.0, size.0, size.1);
                    self.window(place, index == 3);
                }
            }
            _ => icons(34.0),
        }
    }

    /// A window beside the front one, turned away.
    fn leaning(&self, side: f32, near: f32, reach: f32) {
        let corner = |x: f32, half: f32| {
            let x = SCREEN.x * 0.5 + side * x;
            [self.at(x, 45.0 - half), self.at(x, 45.0 + half)]
        };
        let ([a, b], [d, c]) = (corner(near + 24.0, 25.0), corner(reach - 32.0, 18.0));
        let fill: Color32 = self.colors.panel;
        let line = Stroke::new(1.0_f32, blend(self.colors.line, self.colors.muted, 0.4));
        self.painter
            .add(Shape::convex_polygon(vec![a, b, c, d], fill, line));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Close,
    Maximize,
    Minimize,
}

impl Button {
    fn named(name: &str) -> Option<Self> {
        match name {
            "close" => Some(Self::Close),
            "maximize" => Some(Self::Maximize),
            "minimize" => Some(Self::Minimize),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, pos2};
    use wiz_ui::Product;

    fn drawn(scene: Scene, value: &str) -> Vec<Shape> {
        let context = egui::Context::default();
        wiz_ui::configure_product_local(&context, Product::ShellWiz);
        let output = context.run_ui(egui::RawInput::default(), |ui| {
            let place = Rect::from_min_size(pos2(10.0, 10.0), SCREEN);
            scene.paint(ui.painter(), place, value);
        });
        output.shapes.into_iter().map(|part| part.shape).collect()
    }

    #[test]
    fn every_value_has_a_picture_of_its_own() {
        for (scene, values) in [
            (
                Scene::Fit,
                &[
                    "zoom",
                    "scaled",
                    "stretched",
                    "centered",
                    "wallpaper",
                    "spanned",
                ][..],
            ),
            (
                Scene::Buttons,
                &[
                    ":minimize,maximize,close",
                    "close,maximize,minimize:",
                    ":close",
                    "close:",
                    "close:minimize,maximize",
                ],
            ),
            (
                Scene::Placement,
                &["automatic", "center", "pointer", "manual"],
            ),
            (
                Scene::Switcher,
                &[
                    "icons",
                    "icons+thumbnails",
                    "icons+preview",
                    "preview",
                    "coverflow",
                    "timeline",
                ],
            ),
        ] {
            let pictures: Vec<_> = values.iter().map(|value| drawn(scene, value)).collect();
            for (index, picture) in pictures.iter().enumerate() {
                assert!(!picture.is_empty());
                let same = pictures[..index].contains(picture);
                assert!(!same, "{scene:?} {}", values[index]);
            }
        }
    }
}
