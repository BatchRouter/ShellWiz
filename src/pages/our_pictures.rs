//! The card with the pictures that we draw.
use crate::{
    center::{self, Job},
    wallpapers::{self, Kind, Tint, choice},
};
use eframe::egui::{
    self, ColorImage, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2,
    vec2,
};
use wiz_ui::{palette, settings::settings_card, watch::Files};

const COLUMNS: usize = 5;
/// Enough pixels for a tile on a display with double density.
const THUMBNAIL: (u32, u32) = (320, 200);

#[derive(Default)]
pub struct Pictures {
    chosen: Option<Kind>,
    watch: Option<Files>,
    read: Job<Option<Kind>>,
    save: Job<Result<(), String>>,
    error: Option<String>,
    /// Each with the colors it was drawn in.
    tiles: [Option<(Tint, TextureHandle)>; 10],
    drawing: Job<(usize, Tint, ColorImage)>,
}

impl Pictures {
    /// The one that was clicked. `in_use` is false while something else is
    /// behind the icons, so that nothing here is marked then.
    pub fn show(&mut self, ui: &mut Ui, in_use: bool) -> Option<Kind> {
        self.follow(ui);
        let tint = wallpapers::tint_now(ui.ctx());
        self.draw_next(ui, tint);
        let mut clicked = None;
        let hint = "Drawn for your displays, in your colors.";
        settings_card(ui, "Our pictures", Some(hint), |ui| {
            if let Some(error) = &self.error {
                center::warning(ui, error);
            }
            let chosen = self.chosen.filter(|_| in_use);
            let gap = 8.;
            let columns = COLUMNS as f32;
            let width = ((ui.available_width() - gap * (columns - 1.)) / columns).floor();
            let size = vec2(width, (width * 10. / 16.).round());
            for row in Kind::ALL.chunks(COLUMNS) {
                let drawn = ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for &kind in row {
                        if self.tile(ui, kind, size, chosen == Some(kind)) {
                            clicked = Some(kind);
                        }
                    }
                });
                if row.first() == Some(&Kind::Silk) {
                    crate::mark::show(ui, "", "Our pictures", drawn.response.rect);
                }
            }
        });
        if let Some(kind) = clicked {
            self.chosen = Some(kind);
            self.save.start(ui, move || choice::store(kind));
        }
        clicked
    }

    /// Takes what is ready, and reads again when the file has changed.
    fn follow(&mut self, ui: &Ui) {
        if self.watch.is_none() {
            let file = choice::path().into_iter().collect();
            self.watch = Some(Files::new(ui.ctx(), file));
            self.read.start(ui, choice::load);
        }
        if self.watch.as_ref().is_some_and(Files::changed) {
            self.read.start(ui, choice::load);
        }
        if let Some(chosen) = self.read.finished() {
            self.chosen = chosen;
        }
        if let Some(Err(error)) = self.save.finished() {
            self.error = Some(error);
            self.read.start(ui, choice::load);
        }
    }

    /// One at a time, so that opening the page does not keep the machine busy.
    fn draw_next(&mut self, ui: &Ui, tint: Tint) {
        if let Some((at, of, picture)) = self.drawing.finished() {
            let texture = ui
                .ctx()
                .load_texture("our picture", picture, TextureOptions::LINEAR);
            self.tiles[at] = Some((of, texture));
        }
        if self.drawing.busy() {
            return;
        }
        let drawn = |tile: &Option<(Tint, _)>| tile.as_ref().is_some_and(|(of, _)| *of == tint);
        if let Some(at) = self.tiles.iter().position(|tile| !drawn(tile)) {
            let kind = Kind::ALL[at];
            self.drawing.start(ui, move || {
                let picture = wallpapers::preview(kind, tint, THUMBNAIL.0, THUMBNAIL.1);
                (at, tint, picture)
            });
        }
    }

    fn tile(&self, ui: &mut Ui, kind: Kind, size: egui::Vec2, chosen: bool) -> bool {
        let answer = ui.vertical(|ui| {
            ui.set_width(size.x);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            response.widget_info(|| {
                let radio = egui::WidgetType::RadioButton;
                egui::WidgetInfo::selected(radio, true, chosen, kind.name())
            });
            let colors = palette(ui.ctx());
            ui.painter().rect_filled(rect, 8, colors.bg);
            let at = Kind::ALL.iter().position(|&other| other == kind);
            if let Some((_, texture)) = at.and_then(|at| self.tiles[at].as_ref()) {
                let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
                egui::Image::new(texture)
                    .uv(whole)
                    .corner_radius(8)
                    .paint_at(ui, rect);
            }
            let line = if chosen || response.has_focus() {
                Stroke::new(3.0_f32, colors.accent)
            } else if response.hovered() {
                Stroke::new(1.5_f32, colors.accent)
            } else {
                Stroke::new(1.0_f32, colors.line)
            };
            ui.painter().rect_stroke(rect, 8, line, StrokeKind::Inside);
            ui.label(kind.name());
            response.clicked()
        });
        answer.inner
    }
}
