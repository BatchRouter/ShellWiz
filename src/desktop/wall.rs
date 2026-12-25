//! The desktop behind the windows: wallpaper, clock, shortcuts and cards.
use super::*;
#[cfg(target_os = "linux")]
use crate::widgets::Screen;
pub struct Desktop {
    wallpaper: Option<(usize, egui::TextureHandle)>,
    pending: Option<std::sync::mpsc::Receiver<(usize, egui::ColorImage)>>,
    disks: Vec<native::Disk>,
    refreshed: std::time::Instant,
    capture: bool,
    #[cfg(target_os = "linux")]
    pub icons: crate::desktop_icons::Icons,
    /// `Some(None)` when this desktop has no picture of its own.
    #[cfg(target_os = "linux")]
    picture: Option<Option<crate::desktop_picture::Picture>>,
    #[cfg(target_os = "linux")]
    board: crate::widgets::Board,
    /// The displays and when they were last asked for.
    #[cfg(target_os = "linux")]
    displays: (std::time::Instant, Vec<crate::displays::Display>),
}

impl Desktop {
    pub fn new(capture: bool) -> Self {
        Self {
            wallpaper: None,
            pending: None,
            disks: if capture {
                vec![native::Disk {
                    name: "C:".into(),
                    path: "C:\\".into(),
                    free: 320 * 1024 * 1024 * 1024,
                    total: 512 * 1024 * 1024 * 1024,
                }]
            } else {
                native::disks()
            },
            refreshed: std::time::Instant::now(),
            capture,
            #[cfg(target_os = "linux")]
            icons: Default::default(),
            #[cfg(target_os = "linux")]
            picture: None,
            #[cfg(target_os = "linux")]
            board: Default::default(),
            #[cfg(target_os = "linux")]
            displays: (std::time::Instant::now(), Vec::new()),
        }
    }
    pub fn loaded(&self) -> bool {
        self.wallpaper.is_some()
    }
    pub fn prepare(&mut self, ctx: &egui::Context, theme: usize, own_picture: bool) {
        if !self.capture && self.refreshed.elapsed().as_secs() > 30 {
            self.disks = native::disks();
            self.refreshed = std::time::Instant::now();
            // The desktop's settings may not have answered the first time.
            #[cfg(target_os = "linux")]
            self.picture.take_if(|picture| picture.is_none());
        }
        #[cfg(target_os = "linux")]
        if !own_picture {
            self.picture = None;
        } else if let Some(picture) = self
            .picture
            .get_or_insert_with(|| crate::desktop_picture::Picture::follow(ctx))
        {
            picture.prepare(ctx);
            // The large Wiz wallpaper is not needed now.
            self.wallpaper = None;
            return;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = own_picture;
        if let Some(rx) = &self.pending
            && let Ok((id, image)) = rx.try_recv()
        {
            self.wallpaper = Some((
                id,
                ctx.load_texture("scenery", image, egui::TextureOptions::LINEAR),
            ));
            self.pending = None;
        }
        if self.pending.is_none() && self.wallpaper.as_ref().map(|(id, _)| *id) != Some(theme) {
            let (tx, rx) = std::sync::mpsc::channel();
            self.pending = Some(rx);
            let ctx = ctx.clone();
            // Not when only pictures of the pages are made.
            #[cfg(target_os = "linux")]
            let keep = !self.capture;
            std::thread::spawn(move || {
                let painting = art::wallpaper(theme);
                #[cfg(target_os = "linux")]
                if keep {
                    use crate::desktop_picture::{Own, ground};
                    ground::keep(Own::load().lock.then_some(&painting));
                }
                let _ = tx.send((theme, painting));
                ctx.request_repaint();
            });
        }
    }
    #[cfg(target_os = "linux")]
    fn waiting(&self) -> bool {
        matches!(&self.picture, Some(Some(picture)) if picture.waiting())
    }
    /// Whether everything is ready to cover the desktop below.
    #[cfg(target_os = "linux")]
    pub fn ready(&self) -> bool {
        self.picture.is_some() && !self.waiting() || self.wallpaper.is_some()
    }
    /// Draws the person's own picture on every display. False when there is none.
    pub fn paint_picture(&mut self, ui: &Ui, area: Rect, origin: (i32, i32)) -> bool {
        #[cfg(target_os = "linux")]
        if let Some(Some(picture)) = &mut self.picture {
            picture.paint(ui.painter(), area, origin);
            return true;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (ui, area, origin);
        false
    }
    pub fn paint(&self, ui: &mut Ui, area: Rect) {
        if let Some((_, image)) = &self.wallpaper {
            ui.painter().image(
                image.id(),
                area,
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                C::WHITE,
            );
        } else {
            ui.painter().rect_filled(area, 0, colors().bg);
        }
    }
    pub fn ui(&self, ui: &mut Ui, bounds: Rect, model: &Model, background: bool) -> Option<Action> {
        let mut action = None;
        let p = ui.painter();
        let inset = (bounds.width() * 0.03).clamp(23., 54.);
        let left = bounds.left() + inset;
        let top = bounds.top() + inset;
        let right = bounds.right() - inset;
        if model.appearance.desktop_clock {
            let factor = (bounds.width() / 1410.).clamp(0.82, 1.35);
            p.text(
                pos2(right, top - 5.),
                Align2::RIGHT_TOP,
                &model.clock,
                font(ui.ctx(), 64. * factor, LABEL),
                colors().text,
            );
            p.text(
                pos2(right, top + 71. * factor),
                Align2::RIGHT_TOP,
                &model.long_date,
                font(ui.ctx(), 18. * factor, LABEL),
                colors().muted,
            );
        }
        let badge = Rect::from_min_size(pos2(left, top), vec2(151., 43.));
        let resp = ui
            .interact(badge, ui.id().with("settings"), Sense::click())
            .on_hover_text("Desktop settings");
        if resp.hovered() {
            p.rect_filled(badge.expand(6.), 9, C::from_white_alpha(14));
        }
        crate::sunset::paint(
            p,
            Rect::from_min_size(badge.min, Vec2::splat(40.)),
            "settings",
        );
        p.text(
            pos2(left + 50., badge.center().y - 1.),
            Align2::LEFT_CENTER,
            "Settings",
            font(ui.ctx(), 21., BRAND),
            colors().text,
        );
        if resp.clicked() {
            action = Some(Action::Settings)
        }
        let shortcut_top = top + 75.;
        let height = (bounds.height() - inset - 100.).clamp(210., 530.);
        for (i, (name, glyph)) in [
            ("Home", Icon::Folder),
            ("Documents", Icon::Document),
            ("Downloads", Icon::Extract),
            ("Pictures", Icon::Image),
        ]
        .iter()
        .filter(|_| model.appearance.desktop_shortcuts)
        .enumerate()
        {
            let Some(entry) = model.places.iter().find(|e| e.label == *name) else {
                continue;
            };
            let y = shortcut_top + i as f32 * (height / 4.).clamp(76., 98.);
            if y + 84. > bounds.bottom() - 48. {
                break;
            }
            let tile = Rect::from_min_size(pos2(left - 9., y), vec2(99., 84.));
            let hit = ui.interact(tile, ui.id().with(("place", name)), Sense::click());
            if hit.hovered() || hit.has_focus() {
                p.rect(
                    tile,
                    12,
                    C::from_white_alpha(20),
                    Stroke::new(1.0_f32, C::from_white_alpha(33)),
                    StrokeKind::Inside,
                );
            }
            let at =
                Rect::from_center_size(pos2(tile.center().x, tile.top() + 29.), Vec2::splat(43.));
            if !model.appearance.sunset_icons
                || !crate::sunset::paint(p, at, wiz_icons::identity::folder(name))
            {
                p.rect(
                    at,
                    11,
                    colors().panel,
                    Stroke::new(1.0_f32, colors().line),
                    StrokeKind::Inside,
                );
                icons::paint(p, at.shrink(8.), *glyph, colors().accent, art::ACCENTS[0]);
            }
            p.text(
                pos2(tile.center().x, tile.top() + 65.),
                Align2::CENTER_CENTER,
                *name,
                font(ui.ctx(), 13., LABEL),
                colors().text,
            );
            if hit.clicked() {
                action = Some(Action::Launch(entry.clone()))
            }
        }

        if model.appearance.storage
            && bounds.width() > 700.
            && bounds.height() > 460.
            && !self.disks.is_empty()
        {
            let shown = &self.disks[..self.disks.len().min(2)];
            let height = storage_height(shown.len());
            let card = Rect::from_min_size(
                pos2(right - 244., bounds.bottom() - inset - height),
                vec2(244., height),
            );
            action = storage_card(ui, card, shown, &model.apps).or(action);
        }
        let button = Rect::from_min_size(
            pos2(left, bounds.bottom() - inset - 37.),
            vec2(if background { 256. } else { 194. }, 37.),
        );
        if background && cfg!(not(windows)) {
            // Signing out is in Start.
        } else if background {
            p.text(
                button.left_center(),
                Align2::LEFT_CENTER,
                "Ctrl + Alt + F11   ·   Return to Windows",
                font(ui.ctx(), 13., LABEL),
                colors().muted,
            );
        } else if cfg!(windows) && control(ui, button, "Separate desktop…", Icon::Forward, false)
        {
            action = Some(Action::Session);
        }
        action
    }

    /// Every display's widgets. `bounds` is the main one above the taskbar.
    #[cfg(target_os = "linux")]
    pub fn widgets(&mut self, ui: &mut Ui, bounds: Rect, model: &Model) -> Option<Action> {
        let screens = self.screens(ui.ctx(), bounds, model);
        let (action, taken) = self.board.show(ui, &screens, model, &self.disks);
        self.icons.taken = taken;
        action
    }

    /// The displays where they are in the window that covers them all.
    #[cfg(target_os = "linux")]
    fn screens(&mut self, ctx: &egui::Context, bounds: Rect, model: &Model) -> Vec<Screen> {
        if self.displays.0.elapsed().as_secs() >= 2 || self.displays.1.is_empty() {
            self.displays = (
                std::time::Instant::now(),
                crate::displays::all().unwrap_or_default(),
            );
        }
        let px = ctx.pixels_per_point();
        let whole = native::virtual_screen();
        let zero = ctx.content_rect().min - vec2(whole.left as f32, whole.top as f32) / px;
        let bar = model.appearance.bar_size.measures().height * native::dpi() / px;
        let mut screens: Vec<_> = self
            .displays
            .1
            .iter()
            .map(|display| {
                let at = display.bounds;
                let corner = |x: i32, y: i32| zero + vec2(x as f32, y as f32) / px;
                let mut area =
                    Rect::from_min_max(corner(at.left, at.top), corner(at.right, at.bottom));
                area.max.y -= bar;
                Screen {
                    name: display.device.clone(),
                    area,
                    primary: display.primary,
                }
            })
            .collect();
        // There is always a main display, also without an answer.
        if !screens.iter().any(|screen| screen.primary) {
            match screens.first_mut() {
                Some(screen) => screen.primary = true,
                None => screens.push(Screen {
                    name: String::new(),
                    area: bounds,
                    primary: true,
                }),
            }
        }
        screens
    }
}
