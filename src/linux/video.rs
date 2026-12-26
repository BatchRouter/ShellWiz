//! The video behind the icons, as the desktop draws it.
#[path = "video/player.rs"]
pub mod player;
#[path = "video/watch.rs"]
mod watch;

use crate::{
    desktop_picture::{self, Mode, Own},
    displays, video,
};
use eframe::egui::{
    Color32, ColorImage, Context, Painter, Pos2, Rect, TextureHandle, TextureOptions, pos2, vec2,
};
use player::Player;
use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};
use wiz_ui::watch::Files;

/// A part that was just installed, or a drive that is back, is noticed.
const AGAIN: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct Wall {
    files: Option<Files>,
    playing: Option<Playing>,
    /// Some display has no graphics card behind it.
    slow: bool,
}

struct Playing {
    path: PathBuf,
    player: Arc<Player>,
    asked: Arc<watch::Asked>,
    texture: Option<TextureHandle>,
    screens: Vec<[i32; 4]>,
    next_look: Instant,
    again: Option<Instant>,
}

impl Drop for Playing {
    fn drop(&mut self) {
        self.asked.over.store(true, Ordering::Relaxed);
    }
}

impl Playing {
    fn start(path: PathBuf, slow: bool, ctx: &Context) -> Self {
        let most = if slow { video::SLOW_RATE } else { video::RATE };
        let player = Arc::new(Player::new(path.clone(), most, ctx.clone()));
        let asked = Arc::new(watch::Asked::default());
        // Held weakly: the player ends with the desktop's hold on it.
        let weak = Arc::downgrade(&player);
        watch::start(asked.clone(), move |play| {
            if let Some(player) = weak.upgrade() {
                player.set_playing(play);
            }
        });
        Self {
            path,
            player,
            asked,
            texture: None,
            screens: Vec::new(),
            next_look: Instant::now(),
            again: None,
        }
    }
}

impl Wall {
    /// `slow` when the processor does the drawing.
    pub fn prepare(&mut self, ctx: &Context, slow: bool) {
        let first = self.files.is_none();
        let files = self
            .files
            .get_or_insert_with(|| Files::new(ctx, desktop_picture::path().into_iter().collect()));
        if files.changed() || first || self.slow != slow {
            self.slow = slow;
            let own = Own::load();
            let wanted = own.video.filter(|_| own.mode == Mode::Video);
            if self.playing.as_ref().map(|playing| &playing.path) != wanted.as_ref() {
                self.playing = wanted.map(|path| Playing::start(path, slow, ctx));
            }
            if let Some(playing) = &self.playing {
                playing
                    .asked
                    .stop_on_battery
                    .store(own.battery, Ordering::Relaxed);
            }
        }
        let Some(playing) = &mut self.playing else {
            return;
        };
        let calm = ctx.global_style().animation_time == 0.0;
        playing.asked.calm.store(calm, Ordering::Relaxed);
        if playing.player.trouble().is_some() {
            playing.texture = None;
            let again = *playing.again.get_or_insert_with(|| Instant::now() + AGAIN);
            if again <= Instant::now() {
                let path = playing.path.clone();
                let battery = playing.asked.stop_on_battery.load(Ordering::Relaxed);
                let next = Playing::start(path, slow, ctx);
                next.asked.stop_on_battery.store(battery, Ordering::Relaxed);
                *playing = next;
            } else {
                ctx.request_repaint_after(again - Instant::now());
            }
            return;
        }
        if let Some(picture) = playing.player.picture() {
            show(ctx, &mut playing.texture, picture);
        }
        if playing.next_look <= Instant::now() {
            playing.next_look = Instant::now() + Duration::from_secs(2);
            playing.screens = displays::all()
                .unwrap_or_default()
                .iter()
                .map(|display| {
                    let at = display.bounds;
                    [at.left, at.top, at.right, at.bottom]
                })
                .collect();
        }
    }

    /// False while there is no picture of a video to show.
    pub fn paint(&self, painter: &Painter, corner: Pos2, origin: (i32, i32)) -> bool {
        let Some(playing) = &self.playing else {
            return false;
        };
        let Some(texture) = &playing.texture else {
            return false;
        };
        let scale = painter.pixels_per_point();
        let size = texture.size().map(|side| side as u32);
        for &[left, top, right, bottom] in &playing.screens {
            let at = corner + vec2((left - origin.0) as f32, (top - origin.1) as f32) / scale;
            let place = vec2((right - left) as f32, (bottom - top) as f32);
            let [u0, v0, u1, v1] = video::cut(size, [place.x, place.y]);
            painter.image(
                texture.id(),
                Rect::from_min_size(at, place / scale),
                Rect::from_min_max(pos2(u0, v0), pos2(u1, v1)),
                Color32::WHITE,
            );
        }
        !playing.screens.is_empty()
    }
}

fn show(ctx: &Context, texture: &mut Option<TextureHandle>, picture: ColorImage) {
    match texture {
        Some(texture) => texture.set(picture, TextureOptions::LINEAR),
        None => *texture = Some(ctx.load_texture("video", picture, TextureOptions::LINEAR)),
    }
}
