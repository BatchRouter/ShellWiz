//! Small moving pictures of windows on an X11 desktop. A desktop with effects
//! keeps a picture of every window. The X server makes it small for us, so
//! little is copied, and it does so only when something in the window changed.
use eframe::egui::{
    Color32, ColorImage, Context, Pos2, Rect, TextureHandle, TextureOptions, Ui, Vec2, ViewportId,
};
use std::{
    collections::HashMap,
    error::Error,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection as _,
    protocol::{
        Event,
        composite::ConnectionExt as _,
        damage::{ConnectionExt as _, ReportLevel},
        render::{ConnectionExt as _, CreatePictureAux, PictOp, PictType, Transform},
        xproto::{
            AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask, ImageFormat,
            MapState, Window,
        },
    },
    rust_connection::RustConnection,
};

/// At most 15 pictures a second.
const STEP: Duration = Duration::from_millis(66);
/// Without a picture for so long, there will not be one.
const PATIENCE: Duration = Duration::from_millis(400);
/// A window without a picture is asked again after this.
const AGAIN: Duration = Duration::from_secs(2);

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Shared {
    wishes: HashMap<Window, Wish>,
    /// Windows without a picture, such as minimized ones.
    failed: HashMap<Window, Instant>,
    running: bool,
}

#[derive(Default)]
struct Wish {
    /// How many places show it.
    users: usize,
    /// In pixels. The picture fits into this.
    room: [u16; 2],
    /// Counts the pictures.
    number: u64,
    picture: Option<Arc<ColorImage>>,
}

fn shared() -> MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The picture of one window in one place.
pub struct Picture {
    window: Window,
    since: Instant,
    number: u64,
    texture: Option<TextureHandle>,
}

impl Picture {
    pub fn of(window: isize) -> Option<Self> {
        let window = Window::try_from(window).ok()?;
        let mut shared = shared();
        if shared
            .failed
            .get(&window)
            .is_some_and(|at| at.elapsed() < AGAIN)
        {
            return None;
        }
        shared.wishes.entry(window).or_default().users += 1;
        Some(Self {
            window,
            since: Instant::now(),
            number: 0,
            texture: None,
        })
    }

    /// Draws the newest one in the middle of `area`. False when there is none.
    pub fn show(&mut self, ui: &Ui, area: Rect) -> bool {
        let scale = ui.ctx().pixels_per_point();
        let room = [area.width(), area.height()].map(|side| (side * scale).floor().max(1.) as u16);
        if let Some(new) = self.newest(ui.ctx(), room) {
            match &mut self.texture {
                Some(texture) => texture.set(new, TextureOptions::LINEAR),
                None => {
                    let name = format!("window {}", self.window);
                    let texture = ui.ctx().load_texture(name, new, TextureOptions::LINEAR);
                    self.texture = Some(texture);
                }
            }
        }
        let Some(texture) = &self.texture else {
            let left = PATIENCE.saturating_sub(self.since.elapsed());
            if left.is_zero() {
                shared().failed.insert(self.window, Instant::now());
                return false;
            }
            // Nothing is said yet, because it takes a moment.
            ui.ctx().request_repaint_after(left);
            return true;
        };
        let size = texture.size_vec2();
        let fit = (area.width() / size.x).min(area.height() / size.y);
        // Whole pixels, or it gets blurred.
        let corner = (area.center() - size * fit * 0.5) * scale;
        let corner = Pos2::new(corner.x.round(), corner.y.round()) / scale;
        let place = Rect::from_min_size(corner, size * fit);
        let whole = Rect::from_min_size(Pos2::ZERO, Vec2::splat(1.));
        ui.painter()
            .image(texture.id(), place, whole, Color32::WHITE);
        true
    }

    /// The picture, when there is a newer one than before.
    fn newest(&mut self, ctx: &Context, room: [u16; 2]) -> Option<Arc<ColorImage>> {
        let mut shared = shared();
        let start = !std::mem::replace(&mut shared.running, true);
        let wish = shared.wishes.get_mut(&self.window)?;
        wish.room = room;
        let new = (wish.number != self.number).then(|| wish.picture.clone());
        self.number = wish.number;
        drop(shared);
        if start {
            let ctx = ctx.clone();
            let _ = thread::Builder::new()
                .name("previews".into())
                .spawn(move || {
                    if let Err(error) = work(&ctx) {
                        crate::log(&format!("No live previews: {error}"));
                        // It is tried again for the next window.
                        self::shared().running = false;
                    }
                });
        }
        new.flatten()
    }
}

impl Drop for Picture {
    fn drop(&mut self) {
        let mut shared = shared();
        if let Some(wish) = shared.wishes.get_mut(&self.window) {
            wish.users -= 1;
            if wish.users == 0 {
                shared.wishes.remove(&self.window);
            }
        }
    }
}

/// Runs as long as any picture is on the screen.
fn work(ctx: &Context) -> Result<(), Box<dyn Error>> {
    let desk = Desk::open()?;
    let mut sources: HashMap<Window, Source> = HashMap::new();
    loop {
        let wanted: Vec<_> = {
            let mut shared = shared();
            if shared.wishes.is_empty() {
                shared.running = false;
                return Ok(());
            }
            shared
                .wishes
                .iter()
                .map(|(id, wish)| (*id, wish.room))
                .collect()
        };
        sources.retain(|id, source| {
            let stays = wanted.iter().any(|(other, _)| other == id);
            if !stays {
                desk.free(source);
            }
            stays
        });
        while let Some(event) = desk.connection.poll_for_event()? {
            let of = |frame| move |source: &&mut Source| source.frame == frame;
            match event {
                Event::DamageNotify(event) => {
                    desk.connection
                        .damage_subtract(event.damage, x11rb::NONE, x11rb::NONE)?;
                    if let Some(source) = sources.values_mut().find(of(event.drawable)) {
                        source.changed = true;
                    }
                }
                // The picture it had stays the old one.
                Event::ConfigureNotify(event) => {
                    if let Some(source) = sources.values_mut().find(of(event.window)) {
                        source.stale |= source.size != [event.width, event.height];
                    }
                }
                Event::MapNotify(event) => {
                    if let Some(source) = sources.values_mut().find(of(event.window)) {
                        source.stale = true;
                    }
                }
                _ => {}
            }
        }
        for (id, room) in wanted {
            if sources.get(&id).is_none_or(|source| source.stale) {
                if let Some(old) = sources.remove(&id) {
                    desk.free(&old);
                }
                // A window can be gone or minimized.
                let Ok(source) = desk.source(id) else {
                    continue;
                };
                sources.insert(id, source);
            }
            let Some(source) = sources.get_mut(&id) else {
                continue;
            };
            if !std::mem::take(&mut source.changed) && source.room == room {
                continue;
            }
            source.room = room;
            let Ok(picture) = desk.picture(source, room) else {
                source.stale = true;
                continue;
            };
            if let Some(wish) = shared().wishes.get_mut(&id) {
                wish.picture = Some(Arc::new(picture));
                wish.number += 1;
            }
            ctx.request_repaint_of(ViewportId::ROOT);
        }
        thread::sleep(STEP);
    }
}

/// Where the picture of a window comes from.
struct Source {
    /// The window with the header that the window manager put around it.
    frame: Window,
    size: [u16; 2],
    pixmap: u32,
    /// The part of it that can be seen: left, top, width and height.
    part: [i32; 4],
    format: u32,
    damage: u32,
    room: [u16; 2],
    changed: bool,
    stale: bool,
}

struct Desk {
    connection: RustConnection,
    root: Window,
    /// What each kind of window is made of.
    formats: HashMap<u32, u32>,
    /// Four bytes for each point, the last one for what shines through.
    clear: u32,
    around: [u32; 2],
}

impl Desk {
    fn open() -> Result<Self, Box<dyn Error>> {
        let (connection, screen) = RustConnection::connect(None)?;
        let root = connection.setup().roots[screen].root;
        // Each has to be asked before it answers.
        connection.composite_query_version(0, 4)?.reply()?;
        connection.damage_query_version(1, 1)?.reply()?;
        connection.render_query_version(0, 11)?.reply()?;
        let known = connection.render_query_pict_formats()?.reply()?;
        let clear = known.formats.iter().find(|format| {
            let direct = &format.direct;
            format.type_ == PictType::DIRECT
                && format.depth == 32
                && [
                    direct.alpha_shift,
                    direct.red_shift,
                    direct.green_shift,
                    direct.blue_shift,
                ] == [24, 16, 8, 0]
                && direct.alpha_mask == 0xff
        });
        let clear = clear.ok_or("no format with 32 bits")?.id;
        let depths = known.screens.iter().flat_map(|screen| &screen.depths);
        let formats = depths
            .flat_map(|depth| &depth.visuals)
            .map(|kind| (kind.visual, kind.format))
            .collect();
        let mut around = [0; 2];
        for (atom, name) in around
            .iter_mut()
            .zip(["_NET_FRAME_EXTENTS", "_GTK_FRAME_EXTENTS"])
        {
            *atom = connection
                .intern_atom(false, name.as_bytes())?
                .reply()?
                .atom;
        }
        Ok(Self {
            connection,
            root,
            formats,
            clear,
            around,
        })
    }

    /// Left, right, top and bottom of what is around a window.
    fn around(&self, window: Window, atom: u32) -> Result<[i32; 4], Box<dyn Error>> {
        let sides = self
            .connection
            .get_property(false, window, atom, AtomEnum::CARDINAL, 0, 4)?
            .reply()?;
        let sides: Vec<_> = sides.value32().into_iter().flatten().collect();
        Ok(<[u32; 4]>::try_from(sides).map_or([0; 4], |sides| sides.map(|side| side as i32)))
    }

    fn source(&self, window: Window) -> Result<Source, Box<dyn Error>> {
        let connection = &self.connection;
        let mut frame = window;
        loop {
            let tree = connection.query_tree(frame)?.reply()?;
            if tree.parent == self.root || tree.parent == x11rb::NONE {
                break;
            }
            frame = tree.parent;
        }
        let looks = connection.get_window_attributes(frame)?.reply()?;
        if looks.map_state != MapState::VIEWABLE {
            return Err("it is not on the screen".into());
        }
        let format = *self.formats.get(&looks.visual).ok_or("unknown colors")?;
        let whole = connection.get_geometry(frame)?.reply()?;
        let inner = connection.get_geometry(window)?.reply()?;
        let at = connection
            .translate_coordinates(window, frame, 0, 0)?
            .reply()?;
        let [added, shadow] = self.around;
        let part = seen(
            [
                at.dst_x.into(),
                at.dst_y.into(),
                inner.width.into(),
                inner.height.into(),
            ],
            self.around(window, added)?,
            self.around(window, shadow)?,
            [whole.width, whole.height],
        );
        let part = part.ok_or("nothing of it can be seen")?;
        connection.change_window_attributes(
            frame,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::STRUCTURE_NOTIFY),
        )?;
        let pixmap = connection.generate_id()?;
        // Without effects there is no picture to have.
        connection
            .composite_name_window_pixmap(frame, pixmap)?
            .check()?;
        let damage = connection.generate_id()?;
        connection.damage_create(damage, frame, ReportLevel::NON_EMPTY)?;
        Ok(Source {
            frame,
            size: [whole.width, whole.height],
            pixmap,
            part,
            format,
            damage,
            room: [0; 2],
            changed: true,
            stale: false,
        })
    }

    fn free(&self, source: &Source) {
        // What went with its window is an error that nobody has to know.
        let _ = self.connection.damage_destroy(source.damage);
        let _ = self.connection.free_pixmap(source.pixmap);
        let nothing = ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT);
        let _ = self
            .connection
            .change_window_attributes(source.frame, &nothing);
        let _ = self.connection.flush();
    }

    /// The window, small enough for the room.
    fn picture(&self, source: &Source, room: [u16; 2]) -> Result<ColorImage, Box<dyn Error>> {
        let connection = &self.connection;
        let [left, top, width, height] = source.part;
        let mut from = [left, top];
        let mut size = [width as u16, height as u16];
        let (mut drawn, mut format) = (source.pixmap, source.format);
        for next in steps(size, room) {
            let (small, input, output) = (
                connection.generate_id()?,
                connection.generate_id()?,
                connection.generate_id()?,
            );
            connection.create_pixmap(32, small, self.root, next[0], next[1])?;
            connection.render_create_picture(input, drawn, format, &CreatePictureAux::new())?;
            connection.render_create_picture(
                output,
                small,
                self.clear,
                &CreatePictureAux::new(),
            )?;
            connection.render_set_picture_transform(input, shrink(from, size, next))?;
            connection.render_set_picture_filter(input, b"bilinear", &[])?;
            connection.render_composite(
                PictOp::SRC,
                input,
                x11rb::NONE,
                output,
                0,
                0,
                0,
                0,
                0,
                0,
                next[0],
                next[1],
            )?;
            connection.render_free_picture(input)?;
            connection.render_free_picture(output)?;
            if drawn != source.pixmap {
                connection.free_pixmap(drawn)?;
            }
            (drawn, format, from, size) = (small, self.clear, [0; 2], next);
        }
        let [width, height] = size;
        let image = connection
            .get_image(ImageFormat::Z_PIXMAP, drawn, 0, 0, width, height, u32::MAX)?
            .reply();
        connection.free_pixmap(drawn)?;
        let data = image?.data;
        let (points, _) = data.as_chunks::<4>();
        let points = points
            .iter()
            .map(|&[blue, green, red, alpha]| {
                Color32::from_rgba_premultiplied(red, green, blue, alpha)
            })
            .collect();
        Ok(ColorImage::new(size.map(usize::from), points))
    }
}

/// The part of a frame that people see as the window. `inner` is the app in
/// it, with the header `added` around it, or with a shadow of its own inside.
fn seen(inner: [i32; 4], added: [i32; 4], shadow: [i32; 4], whole: [u16; 2]) -> Option<[i32; 4]> {
    let [x, y, width, height] = inner;
    let by = |side: usize| added[side] - shadow[side];
    let (left, top) = ((x - by(0)).max(0), (y - by(2)).max(0));
    let right = (x + width + by(1)).min(whole[0].into());
    let bottom = (y + height + by(3)).min(whole[1].into());
    (right > left && bottom > top).then_some([left, top, right - left, bottom - top])
}

/// The sizes on the way to one that fits. Half of the size is the most that
/// can go at once without leaving points out.
fn steps(size: [u16; 2], room: [u16; 2]) -> Vec<[u16; 2]> {
    let [width, height] = size.map(f32::from);
    let fit = (f32::from(room[0]) / width)
        .min(f32::from(room[1]) / height)
        .min(1.);
    let end = [width * fit, height * fit].map(|side| (side.round() as u16).max(1));
    let mut all = Vec::new();
    let mut now = size;
    while now[0] / 2 > end[0] && now[1] / 2 > end[1] {
        now = now.map(|side| side / 2);
        all.push(now);
    }
    all.push(end);
    all
}

/// Fixed numbers with 16 bits after the point.
fn shrink(from: [i32; 2], size: [u16; 2], to: [u16; 2]) -> Transform {
    let by = |axis: usize| (i32::from(size[axis]) << 16) / i32::from(to[axis]);
    Transform {
        matrix11: by(0),
        matrix12: 0,
        matrix13: from[0] << 16,
        matrix21: 0,
        matrix22: by(1),
        matrix23: from[1] << 16,
        matrix31: 0,
        matrix32: 0,
        matrix33: 1 << 16,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_people_see_of_a_window() {
        // A header of 30 and an edge of 1, inside a wider edge to grab.
        let whole = [820, 650];
        let part = seen([10, 39, 800, 600], [1, 1, 30, 1], [0; 4], whole);
        assert_eq!(part, Some([9, 9, 802, 631]));
        // An app that draws its own header and shadow.
        let part = seen([0, 0, 852, 652], [0; 4], [26, 26, 23, 29], [852, 652]);
        assert_eq!(part, Some([26, 23, 800, 600]));
        assert_eq!(seen([0, 0, 10, 10], [0; 4], [6, 6, 0, 0], [10, 10]), None);
    }

    #[test]
    fn it_gets_small_by_halves() {
        assert_eq!(
            steps([1920, 1080], [240, 160]),
            [[960, 540], [480, 270], [240, 135]]
        );
        assert_eq!(steps([400, 300], [300, 300]), [[300, 225]]);
        // It never gets larger, and never disappears.
        assert_eq!(steps([80, 60], [300, 300]), [[80, 60]]);
        assert_eq!(steps([4000, 10], [100, 100]).last(), Some(&[100, 1]));
    }

    #[test]
    fn a_step_starts_where_the_window_does() {
        let matrix = shrink([9, 12], [800, 600], [400, 200]);
        assert_eq!((matrix.matrix11, matrix.matrix22), (2 << 16, 3 << 16));
        assert_eq!((matrix.matrix13, matrix.matrix23), (9 << 16, 12 << 16));
    }
}
