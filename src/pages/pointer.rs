//! The card for the mouse pointer.
use crate::{
    center::{self, Job},
    pointer::{self, Kind, Status},
};
use eframe::egui::{
    Color32, ColorImage, CornerRadius, Painter, Pos2, Rect, TextureHandle, TextureOptions, Ui,
    Vec2, pos2, vec2,
};
use shellwiz_pictures::pointer::{Colors, Form};
use wiz_ui::{pictures, settings::settings_card};

/// What a small picture of a choice shows.
const SHOWN: [Form; 3] = [Form::Arrow, Form::Finger, Form::Wait];

#[derive(Default)]
pub struct Pointer {
    status: Option<Option<Status>>,
    read: Job<Option<Status>>,
    change: Job<Result<(), String>>,
    error: Option<String>,
    drawn: Vec<(Colors, u32, [TextureHandle; 3])>,
}

impl Pointer {
    pub fn show(&mut self, ui: &mut Ui) {
        if let Some(status) = self.read.finished() {
            self.status = Some(status);
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.read.start(ui, pointer::read);
        }
        if self.status.is_none() && !self.read.busy() {
            self.read.start(ui, pointer::read);
        }
        let Some(Some(status)) = self.status.clone() else {
            return;
        };
        let mut kind = status.ours;
        settings_card(ui, "Mouse pointer", None, |ui| {
            if let Some(error) = &self.error {
                center::warning(ui, error);
            }
            let choices = [
                (None, "Not changed"),
                (Some(Kind::Dark), "Dark"),
                (Some(Kind::Light), "Light"),
            ];
            let answer = pictures(
                ui,
                "Mouse pointer",
                &mut kind,
                &choices,
                |painter, place, choice| self.paint(painter, place, *choice),
            );
            crate::mark::show(ui, "", "Mouse pointer", answer.rect);
            #[cfg(target_os = "linux")]
            if let (None, Some((current, names))) = (kind, &status.others)
                && let Some(name) = super::look::pick(ui, "Pointer", current, names)
                && !self.change.busy()
            {
                self.change.start(ui, move || pointer::choose_other(&name));
            }
        });
        if kind != status.ours && !self.change.busy() {
            // Seen at once, also while the files are written.
            if let Some(Some(status)) = &mut self.status {
                status.ours = kind;
            }
            self.change.start(ui, move || pointer::choose(kind));
        }
    }

    fn paint(&mut self, painter: &Painter, place: Rect, choice: Option<Kind>) {
        let palette = crate::desktop::colors();
        painter.rect_filled(place, 5., palette.bg);
        // Half on dark and half on light, because both have to work.
        let half = Rect::from_min_max(place.center_top(), place.max);
        let other = if palette.light {
            Color32::from_gray(40)
        } else {
            Color32::from_gray(225)
        };
        let right = CornerRadius {
            ne: 5,
            se: 5,
            ..CornerRadius::ZERO
        };
        painter.rect_filled(half, right, other);
        let rgb = |color: Color32| {
            let [r, g, b, _] = color.to_array();
            [r, g, b]
        };
        let (colors, forms) = match choice {
            Some(kind) => (kind.colors(rgb(palette.accent)), SHOWN.len()),
            None => {
                let gray = Colors {
                    body: [150; 3],
                    edge: [250; 3],
                    accent: [150; 3],
                };
                (gray, 1)
            }
        };
        let scale = painter.ctx().pixels_per_point();
        let size = (26. * scale).round() as u32;
        let known = self
            .drawn
            .iter()
            .position(|(own, at, _)| (*own, *at) == (colors, size));
        let known = known.unwrap_or_else(|| {
            let pictures = SHOWN.map(|form| {
                let drawing = form.draw(size, colors, 4);
                let side = drawing.side as usize;
                let image = ColorImage::from_rgba_premultiplied([side, side], &drawing.rgba);
                painter
                    .ctx()
                    .load_texture("pointer", image, TextureOptions::NEAREST)
            });
            // Another accent or display makes the old ones useless.
            self.drawn.retain(|(_, at, _)| *at == size);
            if self.drawn.len() > 8 {
                self.drawn.clear();
            }
            self.drawn.push((colors, size, pictures));
            self.drawn.len() - 1
        });
        let step = place.width() / (forms + 1) as f32;
        for (at, texture) in self.drawn[known].2.iter().take(forms).enumerate() {
            let size = texture.size_vec2() / scale;
            let middle = pos2(place.left() + step * (at + 1) as f32, place.center().y);
            let corner = ((middle - size / 2.) * scale).round() / scale;
            let whole = Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.));
            let place = Rect::from_min_size(corner, vec2(size.x, size.y));
            painter.image(texture.id(), place, whole, Color32::WHITE);
        }
    }
}
