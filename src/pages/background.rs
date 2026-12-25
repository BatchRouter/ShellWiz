//! The picture behind the desktop.
#[path = "../linux/pages/background.rs"]
mod native;

use crate::{
    center::{self, Job},
    desktop::switch_row,
};
use eframe::egui::{
    self, ComboBox, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use native::{Change, Status};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use wiz_ui::{Button, Icon, palette, settings::settings_card};

const COLUMNS: usize = 4;
const SHAPE: f32 = 10. / 16.;
/// Enough pixels for a tile on a display with double density.
const THUMBNAIL: (u32, u32) = (320, 200);
const FITS: [(&str, &str); 6] = [
    ("zoom", "Fill the screen"),
    ("scaled", "Show the whole picture"),
    ("stretched", "Stretch"),
    ("centered", "Center"),
    ("wallpaper", "Tile"),
    ("spanned", "Span all displays"),
];

#[derive(Default)]
pub struct Background {
    status: Option<Option<Status>>,
    read: Job<Option<Status>>,
    change: Job<Result<(), String>>,
    pick: Job<Result<Option<PathBuf>, String>>,
    error: Option<String>,
    all: bool,
    tiles: HashMap<PathBuf, Option<TextureHandle>>,
    /// One at a time, so opening the page does not keep the machine busy.
    loading: Job<(PathBuf, Option<egui::ColorImage>)>,
}

impl Background {
    pub fn show(&mut self, ui: &mut Ui) {
        if let Some(status) = self.read.finished() {
            self.status = Some(status);
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.read.start(ui, native::read);
        }
        match self.pick.finished() {
            Some(Ok(Some(path))) => self.apply(ui, Change::Picture(path)),
            Some(Err(error)) => self.error = Some(error),
            _ => {}
        }
        if let Some((path, picture)) = self.loading.finished() {
            let texture = picture.map(|picture| {
                ui.ctx()
                    .load_texture("background", picture, TextureOptions::LINEAR)
            });
            self.tiles.insert(path, texture);
        }
        if self.status.is_none() && !self.read.busy() {
            self.read.start(ui, native::read);
        }
        let Some(Some(status)) = self.status.clone() else {
            return;
        };
        settings_card(ui, "Background", None, |ui| {
            if let Some(error) = &self.error {
                center::warning(ui, error);
            }
            self.pictures(ui, &status);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.pick.busy(),
                        Button::secondary(Icon::Image, "Choose a picture"),
                    )
                    .clicked()
                {
                    self.pick.start(ui, || {
                        native::pick_file("Choose a background", "Pictures", native::PICTURES)
                    });
                }
                if status.pictures.len() > COLUMNS * 2 {
                    let label = if self.all { "Show fewer" } else { "Show all" };
                    if ui.add(Button::quiet(Icon::Grid, label)).clicked() {
                        self.all = !self.all;
                    }
                }
            });
            self.fit(ui, &status);
            self.slideshow(ui, &status);
        });
    }

    fn apply(&mut self, ui: &Ui, change: Change) {
        if !self.change.busy() {
            self.change.start(ui, move || native::apply(change));
        }
    }

    fn pictures(&mut self, ui: &mut Ui, status: &Status) {
        let shown = if self.all {
            status.pictures.len()
        } else {
            COLUMNS * 2
        };
        let gap = 8.;
        let width = ((ui.available_width() - gap * (COLUMNS - 1) as f32) / COLUMNS as f32).floor();
        let mut chosen = None;
        for row in status.pictures[..shown.min(status.pictures.len())].chunks(COLUMNS) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for path in row {
                    let current = status.current.as_ref() == Some(path);
                    if self.tile(ui, path, vec2(width, (width * SHAPE).round()), current) {
                        chosen = Some(path.clone());
                    }
                }
            });
        }
        if let Some(path) = chosen {
            self.apply(ui, Change::Picture(path));
        }
    }

    fn tile(&mut self, ui: &mut Ui, path: &Path, size: egui::Vec2, current: bool) -> bool {
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        let name = name(path);
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, current, &name)
        });
        if ui.is_rect_visible(rect) {
            let colors = palette(ui.ctx());
            let painter = ui.painter();
            painter.rect_filled(rect, 8, colors.bg);
            match self.tiles.get(path) {
                Some(Some(texture)) => {
                    let whole = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
                    egui::Image::new(texture)
                        .uv(whole)
                        .corner_radius(8)
                        .paint_at(ui, rect);
                }
                Some(None) => {}
                None if !self.loading.busy() => {
                    let path = path.to_owned();
                    self.loading.start(ui, move || {
                        let picture = native::thumbnail(&path, THUMBNAIL.0, THUMBNAIL.1);
                        (path, picture)
                    });
                }
                None => {}
            }
            let line = if current || response.has_focus() {
                Stroke::new(3.0_f32, colors.accent)
            } else if response.hovered() {
                Stroke::new(1.5_f32, colors.accent)
            } else {
                Stroke::new(1.0_f32, colors.line)
            };
            ui.painter().rect_stroke(rect, 8, line, StrokeKind::Inside);
        }
        response.on_hover_text(name).clicked() && !current
    }

    fn fit(&mut self, ui: &mut Ui, status: &Status) {
        let current = FITS
            .iter()
            .find(|(id, _)| *id == status.fit)
            .map_or("No picture", |(_, label)| label);
        let mut change = None;
        center::row(ui, "Size", "", |ui| {
            ComboBox::from_id_salt("background-fit")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (id, label) in FITS {
                        if ui.selectable_label(id == status.fit, label).clicked() {
                            change = Some(id);
                        }
                    }
                });
        });
        if let Some(id) = change {
            self.apply(ui, Change::Fit(id));
        }
    }

    fn slideshow(&mut self, ui: &mut Ui, status: &Status) {
        let Some(before) = &status.slideshow else {
            return;
        };
        let mut show = before.clone();
        switch_row(ui, "Change the picture now and then", &mut show.on);
        if before.on {
            center::row(ui, "Every", "", |ui| {
                ComboBox::from_id_salt("background-delay")
                    .selected_text(duration(show.minutes))
                    .show_ui(ui, |ui| {
                        for minutes in [5, 15, 30, 60, 180, 720, 1440] {
                            ui.selectable_value(&mut show.minutes, minutes, duration(minutes));
                        }
                    });
            });
            switch_row(ui, "In random order", &mut show.random);
        }
        if show != *before {
            self.apply(ui, Change::Slideshow(show));
        }
    }
}

fn duration(minutes: u32) -> String {
    match minutes {
        1440 => "day".into(),
        60 => "hour".into(),
        minutes if minutes % 60 == 0 => format!("{} hours", minutes / 60),
        1 => "minute".into(),
        minutes => format!("{minutes} minutes"),
    }
}

/// `autumn_leaves.jpg` becomes `Autumn leaves`.
fn name(path: &Path) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let text = stem.replace(['_', '-'], " ");
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_times_read_well() {
        assert_eq!(name(Path::new("/a/autumn_leaves-2.jpg")), "Autumn leaves 2");
        assert_eq!(name(Path::new("/")), "");
        assert_eq!(duration(15), "15 minutes");
        assert_eq!(duration(60), "hour");
        assert_eq!(duration(180), "3 hours");
        assert_eq!(duration(1440), "day");
    }
}
