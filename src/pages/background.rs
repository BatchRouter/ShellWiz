//! The picture behind the desktop.
#[path = "../linux/pages/background.rs"]
pub(super) mod native;
#[path = "background/video.rs"]
mod video;

use crate::{
    center::{self, Job},
    desktop::switch_row,
    sketch::Scene,
};
use eframe::egui::{
    self, ComboBox, Rect, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use native::{Change, Mode, Own, Status};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};
use wiz_ui::{Button, Icon, fonts, palette, pictures, settings::settings_card, watch::Files};

const COLUMNS: usize = 4;
const SHAPE: f32 = 10. / 16.;
/// Enough pixels for a tile on a display with double density.
const THUMBNAIL: (u32, u32) = (320, 200);
const MODES: [(Mode, &str); 6] = [
    (Mode::System, "A picture"),
    (Mode::Video, "A video"),
    (Mode::Color, "A plain color"),
    (Mode::Folder, "A folder in turn"),
    (Mode::Displays, "One for each display"),
    (Mode::Ours, "One of ours"),
];
const COLORS: [[u8; 3]; 8] = [
    [0, 0, 0],
    [55, 60, 68],
    [30, 58, 95],
    [22, 84, 89],
    [38, 82, 55],
    [96, 62, 110],
    [122, 48, 56],
    [138, 88, 40],
];
const EVERY: [u32; 7] = [1, 5, 15, 30, 60, 180, 1440];
const FITS: [(&str, &str); 6] = [
    ("zoom", "Fill the screen"),
    ("scaled", "Show the whole picture"),
    ("stretched", "Stretch"),
    ("centered", "Center"),
    ("wallpaper", "Tile"),
    ("spanned", "Span all displays"),
];

#[derive(Default, Clone)]
enum Picking {
    #[default]
    Picture,
    Folder,
    Display(String),
    Video,
}

#[derive(Default)]
pub struct Background {
    status: Option<Option<Status>>,
    watch: Option<Files>,
    read: Job<Option<Status>>,
    change: Job<Result<(), String>>,
    pick: Job<Result<Option<PathBuf>, String>>,
    /// A color that is still being picked.
    draft: Option<[u8; 3]>,
    video: video::Video,
    /// What the chosen file or folder is for.
    picking: Picking,
    error: Option<String>,
    all: bool,
    tiles: HashMap<PathBuf, Option<TextureHandle>>,
    /// One at a time, so opening the page does not keep the machine busy.
    loading: Job<(PathBuf, Option<egui::ColorImage>)>,
}

impl Background {
    /// True when the person chose something that needs our own drawing of the
    /// background. `in_use` is false while a painting is there instead.
    pub fn show(&mut self, ui: &mut Ui, in_use: bool) -> bool {
        if let Some(status) = self.read.finished() {
            self.status = Some(status);
        }
        // The card with our pictures saves the choice on its own.
        let watch = self.watch.get_or_insert_with(|| {
            let file = crate::desktop_picture::path().into_iter().collect();
            Files::new(ui.ctx(), file)
        });
        if watch.changed() {
            self.read.start(ui, native::read);
        }
        if let Some(result) = self.change.finished() {
            self.error = result.err();
            self.read.start(ui, native::read);
        }
        match self.pick.finished() {
            Some(Ok(Some(path))) => self.picked(ui, path),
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
            return false;
        };
        let mut chose = false;
        settings_card(ui, "Background", None, |ui| {
            if let Some(error) = &self.error {
                center::warning(ui, error);
            }
            chose = self.mode(ui, &status.own);
            match status.own.mode {
                Mode::System => self.system(ui, &status),
                Mode::Color => self.color(ui, &status.own),
                Mode::Folder => self.folder(ui, &status.own),
                Mode::Displays => self.displays(ui, &status),
                Mode::Ours => {}
                Mode::Video => self.video(ui, &status.own),
            }
            // Only our own lock screen can show it.
            if in_use && crate::session::own() && crate::wm::ours::get().is_some() {
                self.on_the_lock_screen(ui, &status.own);
            }
        });
        chose
    }

    fn on_the_lock_screen(&mut self, ui: &mut Ui, own: &Own) {
        let mut lock = own.lock;
        switch_row(ui, "Show it blurred on the lock screen", &mut lock);
        if lock != own.lock {
            let own = Own {
                lock,
                ..own.clone()
            };
            self.apply(ui, Change::Own(own));
        }
    }

    fn mode(&mut self, ui: &mut Ui, own: &Own) -> bool {
        let mut mode = own.mode;
        ui.horizontal_wrapped(|ui| {
            for (value, label) in MODES {
                wiz_ui::radio_value(ui, &mut mode, value, label);
            }
        });
        if mode == own.mode {
            return false;
        }
        let own = Own {
            mode,
            before: match mode {
                Mode::Video => own.still(),
                _ => own.before,
            },
            ..own.clone()
        };
        if mode == Mode::Video && own.video.is_none() {
            self.choose(ui, Picking::Video);
        }
        self.apply(ui, Change::Own(own));
        true
    }

    fn system(&mut self, ui: &mut Ui, status: &Status) {
        self.pictures(ui, status);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !self.pick.busy(),
                    Button::secondary(Icon::Image, "Choose a picture"),
                )
                .clicked()
            {
                self.choose(ui, Picking::Picture);
            }
            if status.pictures.len() > COLUMNS * 2 {
                let label = if self.all { "Show fewer" } else { "Show all" };
                if ui.add(Button::quiet(Icon::Grid, label)).clicked() {
                    self.all = !self.all;
                }
            }
        });
        self.fit(ui, status);
        self.slideshow(ui, status);
    }

    fn color(&mut self, ui: &mut Ui, own: &Own) {
        let mut color = self.draft.unwrap_or(own.color);
        ui.horizontal_wrapped(|ui| {
            for choice in COLORS {
                let (rect, response) = ui.allocate_exact_size(vec2(34., 34.), Sense::click());
                let chosen = choice == own.color;
                let [r, g, b] = choice;
                response.widget_info(|| {
                    let label = format!("Color {r} {g} {b}");
                    egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, chosen, label)
                });
                let colors = palette(ui.ctx());
                let line = if chosen || response.has_focus() {
                    Stroke::new(3.0_f32, colors.accent)
                } else {
                    Stroke::new(1.0_f32, colors.line)
                };
                let fill = egui::Color32::from_rgb(r, g, b);
                ui.painter().rect(rect, 8, fill, line, StrokeKind::Inside);
                if response.clicked() {
                    color = choice;
                }
            }
            ui.color_edit_button_srgb(&mut color)
                .on_hover_text("Another color");
        });
        if color != own.color {
            self.draft = Some(color);
        }
        // Saved when it is let go, not while it is being dragged.
        if !ui.input(|input| input.pointer.any_down())
            && !self.change.busy()
            && let Some(color) = self.draft.take()
        {
            let own = Own {
                color,
                ..own.clone()
            };
            self.apply(ui, Change::Own(own));
        }
    }

    fn folder(&mut self, ui: &mut Ui, own: &Own) {
        let shown = own.folder.as_ref().map_or_else(
            || "No folder is chosen.".into(),
            |folder| folder.display().to_string(),
        );
        center::row(ui, "Folder", &shown, |ui| {
            if ui
                .add_enabled(
                    !self.pick.busy(),
                    Button::secondary(Icon::Folder, "Choose a folder"),
                )
                .clicked()
            {
                self.choose(ui, Picking::Folder);
            }
        });
        let mut minutes = own.minutes;
        center::row(ui, "Every", "", |ui| {
            ComboBox::from_id_salt("background-turn")
                .selected_text(duration(minutes))
                .show_ui(ui, |ui| {
                    for choice in EVERY {
                        ui.selectable_value(&mut minutes, choice, duration(choice));
                    }
                });
        });
        if minutes != own.minutes {
            let own = Own {
                minutes,
                ..own.clone()
            };
            self.apply(ui, Change::Own(own));
        }
    }

    fn displays(&mut self, ui: &mut Ui, status: &Status) {
        for display in &status.displays {
            let shown = status
                .own
                .displays
                .get(display)
                .map_or_else(|| "The picture of the system".into(), |path| name(path));
            center::row(ui, display, &shown, |ui| {
                if ui
                    .add_enabled(
                        !self.pick.busy(),
                        Button::secondary(Icon::Image, "Choose a picture"),
                    )
                    .clicked()
                {
                    self.choose(ui, Picking::Display(display.clone()));
                }
            });
        }
    }

    fn choose(&mut self, ui: &Ui, picking: Picking) {
        self.picking = picking.clone();
        self.pick.start(ui, move || match picking {
            Picking::Folder => native::pick_folder("Choose a folder of pictures"),
            Picking::Video => native::pick_file("Choose a video", "Videos", video::VIDEOS),
            _ => native::pick_file("Choose a background", "Pictures", native::PICTURES),
        });
    }

    fn picked(&mut self, ui: &Ui, path: PathBuf) {
        let Some(Some(status)) = &self.status else {
            return;
        };
        let mut own = status.own.clone();
        match &self.picking {
            Picking::Picture => return self.apply(ui, Change::Picture(path)),
            Picking::Folder => own.folder = Some(path),
            Picking::Video => own.video = Some(path),
            Picking::Display(display) => {
                own.displays.insert(display.clone(), path);
            }
        }
        self.apply(ui, Change::Own(own));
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
        let known = FITS.iter().find(|(id, _)| *id == status.fit);
        let mut fit = known.map_or("", |(id, _)| id);
        ui.label(fonts::weight(ui.ctx(), "Size", 600.));
        let answer = pictures(ui, "Size", &mut fit, &FITS, |painter, place, fit| {
            Scene::Fit.paint(painter, place, fit);
        });
        if answer.changed() {
            self.apply(ui, Change::Fit(fit));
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
