//! A magnifier follows the pointer, and a click copies the color under it.

use super::{
    choose::contains,
    native::{self, Scene},
    picture::Picture,
    window::{self, close, pressed},
};
use eframe::egui::{self, Color32, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use std::{cell::RefCell, rc::Rc, time::Duration};

const TITLE: &str = "Pick a color";
/// Pixels to each side of the chosen one, and how large each is shown.
const AROUND: i32 = 7;
const LARGE: f32 = 11.;

pub fn run(scene: Scene) -> Result<(), String> {
    let chosen = Rc::new(RefCell::new(None));
    let said = Rc::clone(&chosen);
    let viewport = native::cover(TITLE, scene.units);
    window::open(TITLE, viewport, move |cc| {
        Box::new(Colors {
            at: None,
            screen: scene.here(),
            picture: scene.picture,
            texture: None,
            window: shellwiz::native::hwnd(cc),
            frames: 0,
            chosen: said,
        })
    })?;
    match chosen.take() {
        Some(color) => super::copy_text(&color),
        None => Ok(()),
    }
}

pub fn hex([red, green, blue, _]: [u8; 4]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

struct Colors {
    /// The pixel that is meant.
    at: Option<[i32; 2]>,
    screen: Option<[i32; 4]>,
    picture: Picture,
    texture: Option<egui::TextureHandle>,
    window: isize,
    frames: u8,
    chosen: Rc<RefCell<Option<String>>>,
}

impl Colors {
    fn take(&self, ctx: &egui::Context) {
        let color = self.at.and_then(|[x, y]| self.picture.at(x, y));
        if let Some(color) = color {
            *self.chosen.borrow_mut() = Some(hex(color));
            close(ctx);
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if pressed(ctx, Modifiers::NONE, Key::Escape) {
            return close(ctx);
        }
        for (key, by) in [
            (Key::ArrowLeft, [-1, 0]),
            (Key::ArrowRight, [1, 0]),
            (Key::ArrowUp, [0, -1]),
            (Key::ArrowDown, [0, 1]),
        ] {
            let held = ctx.input(|input| input.modifiers);
            if pressed(ctx, held, key) {
                let step = if held.shift { 10 } else { 1 };
                self.at = Some(match self.at {
                    Some(at) => moved(at, by.map(|way| way * step), self.picture.size),
                    None => middle(self.screen.unwrap_or(self.picture.whole())),
                });
            }
        }
        if pressed(ctx, Modifiers::NONE, Key::Enter) {
            self.take(ctx);
        }
    }

    /// The large pixels next to the meant one, and its color in letters.
    fn magnifier(&self, ui: &egui::Ui, at: [i32; 2], near: egui::Pos2) {
        let side = (AROUND * 2 + 1) as f32 * LARGE;
        let all = ui.max_rect();
        let size = vec2(side, side + 28.);
        let mut corner = near + vec2(24., 24.);
        if corner.x + size.x > all.right() {
            corner.x = near.x - 24. - size.x;
        }
        if corner.y + size.y > all.bottom() {
            corner.y = near.y - 24. - size.y;
        }
        let painter = ui.painter();
        let card = Rect::from_min_size(corner, size);
        painter.rect_filled(card.expand(3.), 6., Color32::from_black_alpha(230));
        let square = |x: i32, y: i32| {
            let from = corner + vec2((x + AROUND) as f32, (y + AROUND) as f32) * LARGE;
            Rect::from_min_size(from, vec2(LARGE, LARGE))
        };
        for y in -AROUND..=AROUND {
            for x in -AROUND..=AROUND {
                if let Some([r, g, b, _]) = self.picture.at(at[0] + x, at[1] + y) {
                    painter.rect_filled(square(x, y), 0., Color32::from_rgb(r, g, b));
                }
            }
        }
        for (width, color) in [(3_f32, Color32::BLACK), (1_f32, Color32::WHITE)] {
            let line = Stroke::new(width, color);
            painter.rect_stroke(square(0, 0), 0., line, StrokeKind::Outside);
        }
        if let Some(color) = self.picture.at(at[0], at[1]) {
            let under = pos2(card.center().x, card.bottom() - 13.);
            let font = egui::FontId::monospace(15.);
            let center = egui::Align2::CENTER_CENTER;
            painter.text(under, center, hex(color), font, Color32::WHITE);
        }
    }
}

fn middle([left, top, right, bottom]: [i32; 4]) -> [i32; 2] {
    [(left + right) / 2, (top + bottom) / 2]
}

fn moved(at: [i32; 2], by: [i32; 2], size: [usize; 2]) -> [i32; 2] {
    [0, 1].map(|side| (at[side] + by[side]).clamp(0, size[side] as i32 - 1))
}

impl eframe::App for Colors {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if self.frames < 3 {
            self.frames += 1;
            native::take_keyboard(self.window);
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let place = ui.max_rect();
        let scale = self.picture.size[0] as f32 / place.width().max(1.);
        let texture = self.texture.get_or_insert_with(|| {
            let options = egui::TextureOptions::NEAREST;
            ctx.load_texture("screen", self.picture.image(), options)
        });
        let all = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        ui.painter().image(texture.id(), place, all, Color32::WHITE);
        let response = ui.interact(place, ui.id().with("screen"), Sense::click());
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        let moved = ctx.input(|input| input.pointer.delta() != egui::Vec2::ZERO);
        if let Some(pointer) = response.hover_pos()
            && (moved || response.clicked() || self.at.is_none())
        {
            let at = (pointer - place.min) * scale;
            let at = [at.x as i32, at.y as i32];
            if contains(self.picture.whole(), at) {
                self.at = Some(at);
            }
        }
        self.keys(&ctx);
        if response.clicked() {
            self.take(&ctx);
        }
        if let Some(at) = self.at {
            let near = place.min + vec2(at[0] as f32, at[1] as f32) / scale;
            self.magnifier(ui, at, near);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_is_written_as_six_letters() {
        assert_eq!(hex([0, 171, 255, 255]), "#00abff");
        assert_eq!(moved([0, 9], [-1, 10], [4, 10]), [0, 9]);
        assert_eq!(middle([10, 0, 20, 8]), [15, 4]);
    }
}
