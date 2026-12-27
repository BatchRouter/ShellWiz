//! The pictures of one folder, one at a time. Only the one on the screen and
//! the next one are kept, both already small.
use super::{
    layout::{Album, Size, Turn},
    *,
};
use crate::desktop_picture::pictures_in;
use eframe::egui::{
    self, ColorImage, Context, Sense, TextureHandle, TextureOptions, Ui, UiBuilder,
};
use image::{DynamicImage, ImageDecoder};
use shellwiz::catalog::{Entry, Kind};
use std::{
    fs::File,
    io::{BufRead, BufReader, Seek},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use wiz_ui::{Button, Icon};

/// An empty folder is looked at again this often.
const AGAIN: Duration = Duration::from_secs(60);
const LARGEST_FILE: u64 = 64 * 1024 * 1024;
const TURNS: [(Turn, &str); 3] = [
    (Turn::Minutes, "5 min"),
    (Turn::HalfHour, "30 min"),
    (Turn::Day, "Day"),
];

pub fn size(size: Size) -> Vec2 {
    of_size(
        size,
        [vec2(188., 140.), vec2(WIDTH, 180.), vec2(320., 240.)],
    )
}

fn seconds(turn: Turn) -> u64 {
    match turn {
        Turn::Minutes => 5 * 60,
        Turn::HalfHour => 30 * 60,
        Turn::Day => 24 * 3600,
    }
}

/// Which picture is up and which comes after it. It follows the clock, so that
/// a new start goes on where it was.
fn choose(count: usize, turn: u64) -> Option<(usize, usize)> {
    let count = count as u64;
    (count > 0).then(|| ((turn % count) as usize, ((turn + 1) % count) as usize))
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_secs())
}

pub enum Change {
    Album(Album),
    Open(Entry),
}

type Picture = (PathBuf, Arc<ColorImage>);

struct Loaded {
    /// `None` when the folder has no picture that can be shown.
    current: Option<Picture>,
    next: Option<Picture>,
}

/// What a picture was loaded for: folder, turn and size in pixels.
type Wanted = (PathBuf, u64, [u32; 2]);

#[derive(Default)]
pub struct Photos {
    wanted: Option<Wanted>,
    loading: Option<Receiver<Loaded>>,
    shown: Option<(PathBuf, TextureHandle)>,
    before: Option<TextureHandle>,
    next: Option<Picture>,
    empty: Option<Instant>,
    serial: u64,
    picking: Option<Receiver<Result<Option<PathBuf>, String>>>,
    problem: Option<String>,
}

/// A whole picture, the right way up. `None` for what is no picture, or too
/// large to be opened.
pub fn open(path: &Path) -> Option<DynamicImage> {
    // Only ordinary files: a pipe or device would never finish.
    let about = std::fs::metadata(path).ok()?;
    if !about.is_file() || about.len() > LARGEST_FILE {
        return None;
    }
    read(BufReader::new(File::open(path).ok()?))
}

pub fn read(file: impl BufRead + Seek) -> Option<DynamicImage> {
    let mut reader = image::ImageReader::new(file).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(384 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().ok();
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(turned) = turned {
        picture.apply_orientation(turned);
    }
    Some(picture)
}

fn decode(path: &Path, [width, height]: [u32; 2]) -> Option<ColorImage> {
    let small = open(path)?
        .resize_to_fill(width, height, image::imageops::FilterType::Triangle)
        .to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        small.as_raw(),
    ))
}

/// The picture at `start`, or the first one after it that can be read.
fn readable(
    pictures: &[PathBuf],
    start: usize,
    size: [u32; 2],
    have: &[Picture],
) -> Option<Picture> {
    let later = (0..pictures.len().min(5)).map(|step| &pictures[(start + step) % pictures.len()]);
    later.into_iter().find_map(|path| {
        let kept = have.iter().find(|(known, picture)| {
            known == path && picture.size == size.map(|side| side as usize)
        });
        match kept {
            Some(kept) => Some(kept.clone()),
            None => Some((path.clone(), Arc::new(decode(path, size)?))),
        }
    })
}

fn load((folder, turn, size): &Wanted, have: Vec<Picture>) -> Loaded {
    let pictures = pictures_in(folder);
    let Some((current, next)) = choose(pictures.len(), *turn) else {
        return Loaded {
            current: None,
            next: None,
        };
    };
    let current = readable(&pictures, current, *size, &have);
    let next = (pictures.len() > 1)
        .then(|| readable(&pictures, next, *size, &have))
        .flatten();
    Loaded { current, next }
}

/// The window for choosing a folder, as the background page opens it.
fn pick_folder() -> Result<Option<PathBuf>, String> {
    let picked = Command::new("zenity")
        .args([
            "--file-selection",
            "--directory",
            "--title=Choose a folder of pictures",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "No window for choosing folders is installed.".to_owned())?;
    let path = String::from_utf8_lossy(&picked.stdout);
    let path = path.trim_end_matches('\n');
    Ok((picked.status.success() && !path.is_empty()).then(|| path.into()))
}

impl Photos {
    fn follow(&mut self, ctx: &Context, album: &Album, pixels: [u32; 2]) {
        if let Some(loaded) = self.loading.as_ref().and_then(|l| l.try_recv().ok()) {
            self.loading = None;
            self.empty = loaded.current.is_none().then(Instant::now);
            self.next = loaded.next;
            match loaded.current {
                Some((path, picture)) => {
                    if self.shown.as_ref().is_some_and(|(old, _)| *old != path) {
                        self.serial += 1;
                        self.before = self.shown.take().map(|(_, texture)| texture);
                    }
                    let texture = ctx.load_texture("photo", picture, TextureOptions::LINEAR);
                    self.shown = Some((path, texture));
                }
                None => self.shown = None,
            }
        }
        let Some(folder) = &album.folder else {
            *self = Self {
                picking: self.picking.take(),
                problem: self.problem.take(),
                ..Self::default()
            };
            return;
        };
        let turn = now() / seconds(album.turn);
        let wanted = (folder.clone(), turn, pixels);
        let again = self.empty.is_some_and(|since| since.elapsed() >= AGAIN);
        if self.loading.is_none() && (self.wanted.as_ref() != Some(&wanted) || again) {
            self.wanted = Some(wanted.clone());
            self.empty = None;
            // The next picture is loaded already.
            let have: Vec<_> = self.next.take().into_iter().collect();
            let (send, loaded) = mpsc::channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = send.send(load(&wanted, have));
                ctx.request_repaint();
            });
            self.loading = Some(loaded);
        }
        let wait = match self.empty {
            Some(_) => AGAIN,
            None => Duration::from_secs(seconds(album.turn) - now() % seconds(album.turn)),
        };
        ctx.request_repaint_after(wait);
    }

    fn choose_folder(&mut self, ctx: &Context) {
        if self.picking.is_some() {
            return;
        }
        let (send, picked) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send(pick_folder());
            ctx.request_repaint();
        });
        self.picking = Some(picked);
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        album: &Album,
        editing: bool,
    ) -> Option<Change> {
        let mut change = None;
        if let Some(picked) = self.picking.as_ref().and_then(|p| p.try_recv().ok()) {
            self.picking = None;
            match picked {
                Ok(folder) => {
                    self.problem = None;
                    change = folder.map(|folder| {
                        Change::Album(Album {
                            folder: Some(folder),
                            ..album.clone()
                        })
                    });
                }
                Err(problem) => self.problem = Some(problem),
            }
        }
        let scale = ui.ctx().pixels_per_point();
        let pixels = [rect.width(), rect.height()].map(|side| (side * scale).round() as u32);
        self.follow(ui.ctx(), album, pixels);
        card(ui.painter(), rect, false);
        if let Some((path, texture)) = &self.shown {
            // The kit does not move at all when animations are off.
            let progress = wiz_ui::motion::enter(ui.ctx(), "photos", self.serial);
            if progress >= 1. {
                self.before = None;
            }
            let picture = |texture: &TextureHandle, opacity: f32| {
                egui::Image::new(texture)
                    .corner_radius(16)
                    .tint(Color32::WHITE.gamma_multiply(opacity))
                    .paint_at(ui, rect);
            };
            if let Some(before) = &self.before {
                picture(before, 1.);
            }
            picture(texture, progress);
            if !editing {
                let id = ui.id().with("photo");
                let hit = ui.interact(rect, id, Sense::click());
                hit.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Open the picture")
                });
                if hit.clicked() {
                    change = Some(Change::Open(Entry {
                        label: "Picture".into(),
                        path: path.clone(),
                        kind: Kind::File,
                    }));
                }
                return change;
            }
            // The controls need a ground on top of the picture.
            card(ui.painter(), rect, false);
        }
        line(ui.painter(), rect, 20., "Photos", "");
        let said = match (&self.problem, &album.folder) {
            (Some(problem), _) => problem.as_str(),
            (None, None) => "No folder is chosen.",
            (None, Some(_)) if self.empty.is_some() => "There are no pictures in the folder.",
            (None, Some(_)) => "",
        };
        let low = if editing { 74. } else { 46. };
        let area = Rect::from_min_max(
            rect.min + vec2(14., 30.),
            pos2(rect.right() - 14., rect.bottom() - low),
        );
        words(ui.painter(), area, said, 13., colors().muted);
        if editing || self.empty.is_some() || album.folder.is_none() {
            let y = if editing { 58. } else { 28. };
            let place = Rect::from_center_size(
                pos2(rect.center().x, rect.bottom() - y),
                vec2(rect.width() - 24., 30.),
            );
            let mut child = ui.new_child(UiBuilder::new().max_rect(place).id_salt("folder"));
            let button = Button::secondary(Icon::Folder, "Choose a folder");
            child.vertical_centered(|ui| {
                if ui.add(button).clicked() {
                    self.choose_folder(ui.ctx());
                }
            });
        }
        if editing {
            let width = (rect.width() - 24.) / TURNS.len() as f32;
            for (index, (turn, label)) in TURNS.into_iter().enumerate() {
                let place = Rect::from_min_size(
                    pos2(
                        rect.left() + 12. + index as f32 * width,
                        rect.bottom() - 34.,
                    ),
                    vec2(width - 4., 24.),
                );
                if chip(ui, place, label, album.turn == turn) {
                    change = Some(Change::Album(Album {
                        turn,
                        ..album.clone()
                    }));
                }
            }
        }
        change
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pictures_take_turns() {
        assert_eq!(choose(0, 7), None);
        assert_eq!(choose(1, 7), Some((0, 0)));
        assert_eq!(choose(3, 0), Some((0, 1)));
        assert_eq!(choose(3, 5), Some((2, 0)));
    }

    #[test]
    fn large_pictures_are_made_small_and_broken_ones_passed_over() {
        let folder = std::env::temp_dir().join(format!("shellwiz-photos-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("a.png"), "no picture").unwrap();
        image::RgbImage::new(900, 600)
            .save(folder.join("b.png"))
            .unwrap();
        image::RgbImage::new(100, 100)
            .save(folder.join("c.png"))
            .unwrap();
        let loaded = load(&(folder.clone(), 0, [40, 30]), Vec::new());
        let (path, picture) = loaded.current.unwrap();
        assert_eq!(path, folder.join("b.png"));
        assert_eq!(picture.size, [40, 30]);
        assert_eq!(loaded.next.unwrap().0, folder.join("b.png"));
        let none = load(&(folder.join("none"), 0, [40, 30]), Vec::new());
        assert!(none.current.is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
