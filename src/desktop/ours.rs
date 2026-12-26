//! One of our pictures on the desktop, where the shell draws it without the
//! settings of the system.
use crate::{
    displays,
    wallpapers::{self, Kind, Screen, Screens, Tint, choice},
};
use eframe::egui::{Context, Painter, Rect, TextureHandle, TextureOptions};
use std::{
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use wiz_ui::watch::Files;

type Wanted = (Kind, Tint, Vec<Screen>);
type Drawn = Screens<eframe::egui::ColorImage>;

#[derive(Default)]
pub struct Ours {
    chosen: Option<Kind>,
    watch: Option<Files>,
    screens: Vec<Screen>,
    next_look: Option<Instant>,
    /// What was asked for last.
    wanted: Option<Wanted>,
    pending: Option<Receiver<Drawn>>,
    shown: Screens<TextureHandle>,
    before: Screens<TextureHandle>,
    serial: u64,
}

impl Ours {
    pub fn prepare(&mut self, ctx: &Context) {
        let watch = self.watch.get_or_insert_with(|| {
            let watch = Files::new(ctx, choice::path().into_iter().collect());
            self.chosen = choice::load();
            watch
        });
        if watch.changed() {
            self.chosen = choice::load();
        }
        let Some(kind) = self.chosen else {
            self.wanted = None;
            self.pending = None;
            self.shown.clear();
            self.before.clear();
            return;
        };
        // Displays come and go without a change of the settings.
        if self.next_look.is_none_or(|next| next <= Instant::now()) {
            self.next_look = Some(Instant::now() + Duration::from_secs(2));
            self.screens = screens();
        }
        if let Some(drawn) = self
            .pending
            .as_ref()
            .and_then(|ready| ready.try_recv().ok())
        {
            let load = |(screen, picture)| {
                let texture = ctx.load_texture("ours", picture, TextureOptions::LINEAR);
                (screen, texture)
            };
            self.before = std::mem::replace(&mut self.shown, drawn.into_iter().map(load).collect());
            self.serial += 1;
            self.pending = None;
        }
        let wanted = (kind, wallpapers::tint_now(ctx), self.screens.clone());
        if self.pending.is_none() && self.wanted.as_ref() != Some(&wanted) {
            self.wanted = Some(wanted.clone());
            let (sender, ready) = mpsc::channel();
            self.pending = Some(ready);
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let (kind, tint, screens) = wanted;
                let _ = sender.send(wallpapers::draw_screens(kind, tint, &screens));
                ctx.request_repaint();
            });
        }
    }

    /// False while there is nothing of ours to show.
    pub fn paint(&mut self, painter: &Painter, area: Rect, origin: (i32, i32)) -> bool {
        if self.shown.is_empty() {
            return false;
        }
        let progress = wiz_ui::motion::enter(painter.ctx(), "background", self.serial);
        if progress < 1. && !self.before.is_empty() {
            wallpapers::show(painter, area.min, origin, &self.before, 1.);
            wallpapers::show(painter, area.min, origin, &self.shown, progress);
        } else {
            self.before.clear();
            wallpapers::show(painter, area.min, origin, &self.shown, 1.);
        }
        true
    }
}

fn screens() -> Vec<Screen> {
    let all = displays::all().unwrap_or_default();
    all.into_iter()
        .map(|display| {
            let area = display.bounds;
            Screen(
                area.left,
                area.top,
                (area.right - area.left).max(1) as u32,
                (area.bottom - area.top).max(1) as u32,
            )
        })
        .collect()
}
