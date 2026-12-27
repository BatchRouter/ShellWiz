//! The person's own background picture, drawn at the size of each display.
#[path = "desktop_picture/ground.rs"]
pub mod ground;
#[path = "desktop_picture/own.rs"]
mod own;
pub use own::{Mode, Own, is_picture, path, pictures_in};

use crate::{
    control, displays,
    native::RECT,
    wallpapers::{self, Kind, Screen, Screens, Tint},
};
use eframe::egui::{
    Color32, ColorImage, Context, Painter, Rect, TextureHandle, TextureOptions, Vec2,
};
use image::{DynamicImage, Rgb, RgbImage, imageops};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, Once,
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

const CINNAMON: &str = "org.cinnamon.desktop.background";
const GNOME: &str = "org.gnome.desktop.background";
/// A program that changes several settings does so one at a time.
const SETTLE: Duration = Duration::from_millis(80);
/// How often the displays are looked at, while something is drawn anyway.
const LOOK: Duration = Duration::from_secs(2);

/// Where this desktop keeps its background, if it is known.
pub fn schema() -> Option<&'static str> {
    let schema = match control::desktop() {
        control::Desktop::Cinnamon => CINNAMON,
        control::Desktop::Gnome => GNOME,
        _ => return None,
    };
    control::has_key(schema, "picture-uri").then_some(schema)
}

/// The path inside a `file://` address, or a plain path.
pub fn file(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let Some(encoded) = uri.strip_prefix("file://") else {
        return uri.starts_with('/').then(|| uri.into());
    };
    let mut bytes = Vec::with_capacity(encoded.len());
    let mut rest = encoded.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let digits = [rest.next()?, rest.next()?];
        bytes.push(u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?);
    }
    Some(std::ffi::OsString::from_vec(bytes).into())
}

impl From<RECT> for Screen {
    fn from(area: RECT) -> Self {
        Self(
            area.left,
            area.top,
            (area.right - area.left).max(1) as u32,
            (area.bottom - area.top).max(1) as u32,
        )
    }
}

#[derive(Clone, PartialEq, Eq, Default)]
struct Look {
    picture: Option<PathBuf>,
    fit: String,
    colors: [[u8; 3]; 2],
    /// `horizontal` or `vertical` for two colors, anything else for one.
    shading: String,
    /// One of ours, drawn in the colors that are in use.
    ours: Option<(Kind, Tint)>,
}

/// One `gsettings monitor` for as long as ShellWiz runs, whichever picture
/// follows it.
static WATCH: Watch = Watch::new();

struct Watch {
    started: Once,
    follower: Mutex<Option<Sender<()>>>,
}

impl Watch {
    const fn new() -> Self {
        Self {
            started: Once::new(),
            follower: Mutex::new(None),
        }
    }

    fn follow(&self, follower: Sender<()>, start: impl FnOnce()) {
        *self.follower.lock().unwrap() = Some(follower);
        self.started.call_once(start);
    }

    fn changed(&self) {
        if let Some(follower) = &*self.follower.lock().unwrap() {
            let _ = follower.send(());
        }
    }

    /// Lets the thread that draws for the follower end.
    fn leave(&self) {
        self.follower.lock().unwrap().take();
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        WATCH.leave();
    }
}

pub struct Picture {
    look_again: Sender<()>,
    ready: Receiver<Screens<Arc<ColorImage>>>,
    shown: Screens<TextureHandle>,
    before: Screens<TextureHandle>,
    since: Instant,
    /// Counts the pictures, so that each new one fades in.
    serial: u64,
    next_look: Instant,
    /// The size of the whole desktop at the last look.
    size: Vec2,
    /// The colors at the last look, which ours are drawn in.
    tint: Option<Tint>,
}

impl Picture {
    /// `None` when the desktop keeps its background somewhere else and we
    /// have nothing of our own to show either.
    pub fn follow(ctx: &Context) -> Option<Self> {
        let schema = schema();
        if schema.is_none() && Own::load().mode == Mode::System {
            return None;
        }
        let (look_again, asked) = mpsc::channel();
        let (sender, ready) = mpsc::channel();
        let changed = look_again.clone();
        WATCH.follow(changed, move || {
            if let Some(schema) = schema {
                std::thread::spawn(move || control::watch(schema, None, |_| WATCH.changed()));
            }
        });
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut last = None;
            let mut lock = None;
            while asked.recv().is_ok() {
                while asked.recv_timeout(SETTLE).is_ok() {}
                let state = state(schema);
                let for_lock = Own::load().lock;
                if Some(&state) == last.as_ref() && lock == Some(for_lock) {
                    continue;
                }
                let pictures: Screens<Arc<ColorImage>> = draw_each(&state)
                    .into_iter()
                    .map(|(screen, picture)| (screen, Arc::new(picture)))
                    .collect();
                // On the screen first. What the copies below need can take longer.
                if Some(&state) != last.as_ref() {
                    if sender.send(pictures.clone()).is_err() {
                        return;
                    }
                    ctx.request_repaint();
                }
                if let Some((_, picture)) = pictures.first() {
                    // Ours take their color from the accent. An accent taken
                    // from them in turn would wander with every new drawing.
                    let ours = state.iter().any(|(_, look)| look.ours.is_some());
                    let pixels = if ours { &[][..] } else { &picture.pixels };
                    crate::looks::keep_picture(pixels);
                }
                crate::depth::soft::keep(pictures.iter().map(|(screen, picture)| {
                    let Screen(left, top, width, height) = *screen;
                    let (right, bottom) = (left + width as i32, top + height as i32);
                    ([left, top, right, bottom], &**picture)
                }));
                let first = pictures.first().filter(|_| for_lock);
                ground::keep(first.map(|(_, picture)| &**picture));
                lock = Some(for_lock);
                last = Some(state);
            }
        });
        let now = Instant::now();
        Some(Self {
            look_again,
            ready,
            shown: Vec::new(),
            before: Vec::new(),
            since: now,
            serial: 0,
            next_look: now,
            size: Vec2::ZERO,
            tint: None,
        })
    }

    pub fn prepare(&mut self, ctx: &Context) {
        if let Some(pictures) = self.ready.try_iter().last() {
            let load = |(screen, picture)| {
                let texture = ctx.load_texture("background", picture, TextureOptions::LINEAR);
                (screen, texture)
            };
            self.before =
                std::mem::replace(&mut self.shown, pictures.into_iter().map(load).collect());
            self.since = Instant::now();
            self.serial += 1;
        }
        // Displays come and go without a change of the settings. New colors
        // are looked at right away, for the pictures that follow them.
        let tint = Some(wallpapers::tint_now(ctx));
        let recolored = std::mem::replace(&mut self.tint, tint) != tint;
        // A display that was just plugged in would stay black. Its place can
        // still change right after that, so there is a second look.
        let size = ctx.content_rect().size();
        let resized = std::mem::replace(&mut self.size, size) != size;
        if resized {
            ctx.request_repaint_after(LOOK + Duration::from_millis(50));
        }
        if recolored || resized || self.next_look <= Instant::now() {
            self.next_look = Instant::now() + LOOK;
            let _ = self.look_again.send(());
        }
    }

    /// The desktop below stays visible until the first picture is ready.
    pub fn waiting(&self) -> bool {
        self.shown.is_empty() && self.since.elapsed() < Duration::from_secs(10)
    }

    /// `origin` is the top left corner of the whole desktop in pixels.
    pub fn paint(&mut self, painter: &Painter, area: Rect, origin: (i32, i32)) {
        painter.rect_filled(area, 0, Color32::BLACK);
        // The kit does not move at all when animations are off.
        let progress = wiz_ui::motion::enter(painter.ctx(), "background", self.serial);
        if progress < 1. && !self.before.is_empty() {
            wallpapers::show(painter, area.min, origin, &self.before, 1.);
            wallpapers::show(painter, area.min, origin, &self.shown, progress);
        } else {
            self.before.clear();
            wallpapers::show(painter, area.min, origin, &self.shown, 1.);
        }
    }
}

fn read(schema: &'static str) -> Look {
    let text = |key| {
        if control::has_key(schema, key) {
            control::get(schema, key).unwrap_or_default()
        } else {
            String::new()
        }
    };
    let fit = text("picture-options");
    Look {
        picture: (fit != "none")
            .then(|| file(&text("picture-uri")))
            .flatten(),
        fit,
        colors: ["primary-color", "secondary-color"].map(|key| color(&text(key))),
        shading: text("color-shading-type"),
        ours: None,
    }
}

/// What each display shows now.
fn state(schema: Option<&'static str>) -> Screens<Look> {
    let system = schema.map(read).unwrap_or_default();
    let own = Own::load();
    let turn = (own.still() == Mode::Folder)
        .then(|| {
            let pictures = own.folder.as_deref().map(pictures_in).unwrap_or_default();
            own::turn(&pictures, own.minutes, own::now()).cloned()
        })
        .flatten();
    displays::all()
        .unwrap_or_default()
        .into_iter()
        .map(|display| {
            let look = look_for(&own, &system, turn.clone(), &display.device);
            (display.bounds.into(), look)
        })
        .collect()
}

/// Where we have nothing for a display, it shows what the system says.
fn look_for(own: &Own, system: &Look, turn: Option<PathBuf>, display: &str) -> Look {
    let picture = |path: PathBuf| Look {
        picture: Some(path),
        // A picture for one display cannot span several.
        fit: match system.fit.as_str() {
            "" | "none" | "spanned" => "zoom".into(),
            fit => fit.into(),
        },
        ..system.clone()
    };
    match own.still() {
        // Never: a video stands in front of one of the others.
        Mode::System | Mode::Video => system.clone(),
        Mode::Color => Look {
            colors: [own.color; 2],
            ..Look::default()
        },
        Mode::Folder => turn.map_or_else(|| system.clone(), picture),
        Mode::Displays => own
            .displays
            .get(display)
            .cloned()
            .map_or_else(|| system.clone(), picture),
        Mode::Ours => Look {
            ours: Some((own.ours, wallpapers::saved_tint())),
            ..Look::default()
        },
    }
}

fn draw_each(state: &Screens<Look>) -> Screens<ColorImage> {
    let screens: Vec<Screen> = state.iter().map(|(screen, _)| *screen).collect();
    let same = state.windows(2).all(|pair| pair[0].1 == pair[1].1);
    match state.first() {
        // Drawn together, so that one picture over all displays is one.
        Some((_, look)) if same => draw(look, &screens),
        _ => {
            let mut decoded = HashMap::new();
            state
                .iter()
                .flat_map(|(screen, look)| {
                    let picture = look.picture.as_deref().and_then(|path| {
                        decoded
                            .entry(path.to_owned())
                            .or_insert_with(|| decode(path))
                            .as_ref()
                    });
                    let Screen(_, _, width, height) = *screen;
                    let canvas = compose(picture, look, width, height);
                    let size = [width as usize, height as usize];
                    [(*screen, ColorImage::from_rgb(size, canvas.as_raw()))]
                })
                .collect()
        }
    }
}

fn decode(path: &Path) -> Option<DynamicImage> {
    // Only ordinary files: a pipe or device would never finish.
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let opened = image::ImageReader::open(path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|error| error.to_string())
        .and_then(|reader| reader.decode().map_err(|error| error.to_string()));
    opened
        .map_err(|error| crate::log(&format!("Background {}: {error}", path.display())))
        .ok()
}

/// `#rrggbb`, or the longer `#rrrrggggbbbb`. Black when it is neither.
fn color(text: &str) -> [u8; 3] {
    let digits = text.strip_prefix('#').unwrap_or_default();
    let step = digits.len() / 3;
    if !matches!(digits.len(), 6 | 12) || !digits.is_ascii() {
        return [0; 3];
    }
    [0, 1, 2].map(|part| {
        let at = part * step;
        u8::from_str_radix(&digits[at..at + 2], 16).unwrap_or_default()
    })
}

fn draw(look: &Look, screens: &[Screen]) -> Screens<ColorImage> {
    if let Some((kind, tint)) = look.ours {
        return wallpapers::draw_screens(kind, tint, screens);
    }
    let picture = look.picture.as_deref().and_then(decode);
    let left = screens.iter().map(|screen| screen.0).min().unwrap_or(0);
    let top = screens.iter().map(|screen| screen.1).min().unwrap_or(0);
    let right = screens
        .iter()
        .map(|screen| screen.0 + screen.2 as i32)
        .max();
    let bottom = screens
        .iter()
        .map(|screen| screen.1 + screen.3 as i32)
        .max();
    let whole = (
        (right.unwrap_or(1) - left).max(1) as u32,
        (bottom.unwrap_or(1) - top).max(1) as u32,
    );
    // One picture over all displays is scaled once.
    let spanned = picture
        .as_ref()
        .filter(|_| look.fit == "spanned")
        .map(|picture| fill(picture, whole.0, whole.1));
    screens
        .iter()
        .map(|&screen| {
            let Screen(x, y, width, height) = screen;
            let canvas = if let Some(spanned) = &spanned {
                let (x, y) = ((x - left) as u32, (y - top) as u32);
                imageops::crop_imm(spanned, x, y, width, height).to_image()
            } else {
                compose(picture.as_ref(), look, width, height)
            };
            let size = [width as usize, height as usize];
            (screen, ColorImage::from_rgb(size, canvas.as_raw()))
        })
        .collect()
}

fn fill(picture: &DynamicImage, width: u32, height: u32) -> RgbImage {
    picture
        .resize_to_fill(width, height, imageops::FilterType::CatmullRom)
        .to_rgb8()
}

fn compose(picture: Option<&DynamicImage>, look: &Look, width: u32, height: u32) -> RgbImage {
    let filter = imageops::FilterType::CatmullRom;
    let flat = |picture: &DynamicImage| {
        // Colors show through a picture with clear parts.
        let mut canvas = backdrop(look, width, height);
        let picture = picture.to_rgba8();
        let x = (i64::from(width) - i64::from(picture.width())) / 2;
        let y = (i64::from(height) - i64::from(picture.height())) / 2;
        blend(&mut canvas, &picture, x, y);
        canvas
    };
    let Some(picture) = picture else {
        return backdrop(look, width, height);
    };
    match look.fit.as_str() {
        "scaled" => flat(&picture.resize(width, height, filter)),
        "stretched" => flat(&picture.resize_exact(width, height, filter)),
        "centered" => flat(picture),
        "wallpaper" => {
            let mut canvas = backdrop(look, width, height);
            let tile = picture.to_rgba8();
            for y in (0..height).step_by(tile.height().max(1) as usize) {
                for x in (0..width).step_by(tile.width().max(1) as usize) {
                    blend(&mut canvas, &tile, x.into(), y.into());
                }
            }
            canvas
        }
        _ => flat(&picture.resize_to_fill(width, height, filter)),
    }
}

fn blend(canvas: &mut RgbImage, picture: &image::RgbaImage, left: i64, top: i64) {
    let (width, height) = (i64::from(canvas.width()), i64::from(canvas.height()));
    for (x, y, pixel) in picture.enumerate_pixels() {
        let (x, y) = (left + i64::from(x), top + i64::from(y));
        if x < 0 || y < 0 || x >= width || y >= height {
            continue;
        }
        let alpha = u32::from(pixel[3]);
        let below = canvas.get_pixel_mut(x as u32, y as u32);
        for channel in 0..3 {
            let mixed =
                u32::from(pixel[channel]) * alpha + u32::from(below[channel]) * (255 - alpha);
            below[channel] = ((mixed + 127) / 255) as u8;
        }
    }
}

fn backdrop(look: &Look, width: u32, height: u32) -> RgbImage {
    let [first, second] = look.colors;
    let mix = |at: u32, length: u32| {
        let part = at as f32 / length.saturating_sub(1).max(1) as f32;
        Rgb([0, 1, 2].map(|channel| {
            let (a, b) = (f32::from(first[channel]), f32::from(second[channel]));
            (a + (b - a) * part).round() as u8
        }))
    };
    match look.shading.as_str() {
        "horizontal" => RgbImage::from_fn(width, height, |x, _| mix(x, width)),
        "vertical" => RgbImage::from_fn(width, height, |_, y| mix(y, height)),
        _ => RgbImage::from_pixel(width, height, Rgb(first)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_picture_reuses_the_monitor() {
        let watch = Watch::new();
        let mut started = 0;
        for _ in 0..2 {
            let (follower, asked) = mpsc::channel();
            watch.follow(follower, || started += 1);
            watch.changed();
            assert_eq!(asked.try_recv(), Ok(()));
            watch.leave();
            assert_eq!(asked.try_recv(), Err(mpsc::TryRecvError::Disconnected));
        }
        assert_eq!(started, 1);
    }

    #[test]
    fn a_pipe_as_the_picture_does_not_hold_the_desktop() {
        let pipe = std::env::temp_dir().join(format!("shellwiz-picture-{}", std::process::id()));
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        let look = Look {
            picture: Some(pipe.clone()),
            fit: "zoom".into(),
            colors: [[10, 20, 30]; 2],
            shading: "solid".into(),
            ours: None,
        };
        let (done, drawn) = mpsc::channel();
        std::thread::spawn(move || done.send(draw(&look, &[Screen(0, 0, 4, 4)])));
        let drawn = drawn.recv_timeout(Duration::from_secs(5));
        std::fs::remove_file(pipe).unwrap();
        assert_eq!(drawn.unwrap()[0].1.pixels[0], Color32::from_rgb(10, 20, 30));
    }

    #[test]
    fn addresses_and_colors_are_read() {
        let path = "file:///home/example/Bilder/h%C3%B6st%20%26%20sol%20100%25.jpg";
        assert_eq!(
            file(path),
            Some("/home/example/Bilder/höst & sol 100%.jpg".into())
        );
        assert_eq!(file("/plain/path.png"), Some("/plain/path.png".into()));
        assert_eq!(file(""), None);
        assert_eq!(file("file:///broken%2"), None);
        assert_eq!(color("#102030"), [16, 32, 48]);
        assert_eq!(color("#101020203030"), [16, 32, 48]);
        assert_eq!(color("red"), [0; 3]);
    }

    fn look(fit: &str) -> Look {
        Look {
            fit: fit.into(),
            colors: [[10; 3], [250; 3]],
            ..Look::default()
        }
    }

    #[test]
    fn every_fit_fills_the_display_exactly() {
        let red = DynamicImage::ImageRgb8(RgbImage::from_pixel(20, 10, Rgb([255, 0, 0])));
        let at = |fit: &str, x, y| {
            let canvas = compose(Some(&red), &look(fit), 40, 40);
            assert_eq!(canvas.dimensions(), (40, 40));
            canvas.get_pixel(x, y).0
        };
        for fit in ["zoom", "stretched", "wallpaper"] {
            assert_eq!(at(fit, 0, 0), [255, 0, 0], "{fit}");
            assert_eq!(at(fit, 39, 39), [255, 0, 0], "{fit}");
        }
        assert_eq!(at("scaled", 20, 20), [255, 0, 0]);
        assert_eq!(at("scaled", 20, 5), [10; 3]);
        assert_eq!(at("centered", 20, 20), [255, 0, 0]);
        assert_eq!(at("centered", 5, 20), [10; 3]);
    }

    #[test]
    fn two_colors_run_from_one_edge_to_the_other() {
        let look = Look {
            shading: "vertical".into(),
            ..look("none")
        };
        let canvas = compose(None, &look, 4, 100);
        assert_eq!(canvas.get_pixel(0, 0).0, [10; 3]);
        assert_eq!(canvas.get_pixel(3, 99).0, [250; 3]);
    }

    #[test]
    fn each_display_gets_what_was_chosen_for_it() {
        let system = Look {
            picture: Some("/system.png".into()),
            ..look("spanned")
        };
        let mut own = Own {
            mode: Mode::Displays,
            ..Own::default()
        };
        own.displays.insert("eDP-1".into(), "/mine.png".into());
        let first = look_for(&own, &system, None, "eDP-1");
        assert_eq!(first.picture, Some("/mine.png".into()));
        assert_eq!(first.fit, "zoom");
        assert!(look_for(&own, &system, None, "HDMI-1") == system);
        own.mode = Mode::Color;
        let plain = look_for(&own, &system, None, "eDP-1");
        assert_eq!((plain.picture, plain.colors[0]), (None, own.color));
        own.mode = Mode::Folder;
        assert!(look_for(&own, &system, None, "eDP-1") == system);
        own.mode = Mode::Ours;
        own.ours = Kind::Lake;
        for display in ["eDP-1", "HDMI-1"] {
            let drawn = look_for(&own, &system, None, display);
            assert_eq!(drawn.ours.map(|(kind, _)| kind), Some(Kind::Lake));
            assert_eq!(drawn.picture, None);
        }
    }

    #[test]
    fn a_picture_over_all_displays_is_cut_where_they_meet() {
        let mut wide = RgbImage::from_pixel(80, 40, Rgb([255, 0, 0]));
        for (x, _, pixel) in wide.enumerate_pixels_mut() {
            if x >= 40 {
                *pixel = Rgb([0, 0, 255]);
            }
        }
        let folder = std::env::temp_dir().join(format!("shellwiz-span-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("wide.png");
        wide.save(&path).unwrap();
        let look = Look {
            picture: Some(path),
            ..look("spanned")
        };
        let screens = [Screen(-40, 0, 40, 40), Screen(0, 0, 40, 40)];
        let drawn = draw(&look, &screens);
        assert_eq!(drawn[0].1.pixels[0], Color32::from_rgb(255, 0, 0));
        assert_eq!(drawn[1].1.pixels[39], Color32::from_rgb(0, 0, 255));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
