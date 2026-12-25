//! A picture that stays on the screen, above the other windows.

use super::{
    native,
    picture::Picture,
    window::{self, HEADER, close, pressed},
};
use eframe::egui::{self, Color32, Key, Modifiers, Rect, pos2, vec2};

struct Kept {
    picture: Picture,
    texture: Option<egui::TextureHandle>,
    asked: bool,
}

pub fn run(picture: Picture) -> Result<(), String> {
    let scale = crate::native::dpi();
    let size = vec2(picture.size[0] as f32, picture.size[1] as f32) / scale;
    let viewport = egui::ViewportBuilder::default()
        .with_title("Kept picture")
        .with_app_id(native::KEPT)
        .with_inner_size(size * fit(size, vec2(720., 520.)) + vec2(0., HEADER))
        .with_min_inner_size([240., 60. + HEADER])
        .with_always_on_top();
    window::open("Kept picture", viewport, false, |_| {
        Box::new(Kept {
            picture,
            texture: None,
            asked: false,
        })
    })
}

/// How much something has to shrink to fit, and it never grows.
fn fit(size: egui::Vec2, room: egui::Vec2) -> f32 {
    (room.x / size.x).min(room.y / size.y).min(1.)
}

impl eframe::App for Kept {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if pressed(&ctx, Modifiers::NONE, Key::Escape) {
            close(&ctx);
        }
        if !std::mem::replace(&mut self.asked, true) {
            native::stay_on_top();
        }
        let room = ui.max_rect();
        ui.painter().rect_filled(room, 0., wiz_ui::palette(&ctx).bg);
        let size = vec2(self.picture.size[0] as f32, self.picture.size[1] as f32);
        let size = size / ctx.pixels_per_point();
        let place = Rect::from_center_size(room.center(), size * fit(size, room.size()));
        let texture = self.texture.get_or_insert_with(|| {
            let options = egui::TextureOptions::LINEAR;
            ctx.load_texture("kept", self.picture.image(), options)
        });
        let all = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        ui.painter().image(texture.id(), place, all, Color32::WHITE);
    }
}
