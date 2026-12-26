//! The screen stands still and is dimmed, and one says which part of it.

use super::{
    choose::{self, Area, Kind},
    native::{self, Scene},
    picture::Picture,
    window::{self, busy, close, pressed},
};
use crate::record::{self, Choice, Kept, Target};
use eframe::egui::{
    self, Color32, Key, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle, pos2,
};
use std::{cell::RefCell, rc::Rc, thread, time::Duration};
use wiz_ui::{Button, Icon};

const TITLE: &str = "Take a picture";
const DELAYS: [u8; 4] = [0, 3, 5, 10];
const DIMMED: Color32 = Color32::from_black_alpha(130);

/// What the picker was opened for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum For {
    Picture,
    /// A picture that only goes to the clipboard.
    Clipboard,
    /// A picture of which only the words are wanted.
    Text,
    Video,
}

/// What was chosen. The picture is taken from the scene after the window closed.
#[derive(Clone, Copy)]
struct Chosen {
    area: Area,
    delay: u8,
    pointer: bool,
    video: Option<Choice>,
    page: Option<Page>,
}

/// The window or the part of it that is scrolled, in units of the desktop.
#[derive(Clone, Copy)]
struct Page {
    window: Option<isize>,
    area: record::Area,
}

pub fn run(scene: Scene, purpose: For) -> Result<(), String> {
    let chosen = Rc::new(RefCell::new(None));
    let said = Rc::clone(&chosen);
    let viewport = native::cover(TITLE, scene.units);
    let textures = [scene.picture.image(), scene.pointed.image()];
    let scene = Rc::new(scene);
    let seen = Rc::clone(&scene);
    window::open(TITLE, viewport, true, move |cc| {
        let textures = textures.map(|image| {
            let options = egui::TextureOptions::LINEAR;
            cc.egui_ctx.load_texture("screen", image, options)
        });
        Box::new(Picker {
            state: State::new(&seen, purpose),
            scene: seen,
            textures,
            chosen: said,
        })
    })?;
    let Some(chosen) = chosen.take() else {
        return Ok(());
    };
    if let Some(choice) = chosen.video {
        return super::record::begin(&choice);
    }
    if let Some(page) = chosen.page {
        thread::sleep(Duration::from_secs(chosen.delay.into()));
        let (picture, said) = super::page::take(&scene, page.window, page.area)?;
        return hand_on(purpose, &picture, said.unwrap_or_default());
    }
    let picture = take(&scene, chosen)?;
    hand_on(purpose, &picture, "")
}

fn hand_on(purpose: For, picture: &Picture, said: &str) -> Result<(), String> {
    match purpose {
        For::Clipboard => super::copy(picture),
        For::Text => super::pass_on("words", picture),
        For::Picture | For::Video => super::show_and_say(picture, said),
    }
}

/// With a delay, the screen is looked at again when it is over.
fn take(scene: &Scene, chosen: Chosen) -> Result<Picture, String> {
    let later;
    let scene = if chosen.delay > 0 {
        thread::sleep(Duration::from_secs(chosen.delay.into()));
        later = native::capture()?;
        &later
    } else {
        scene
    };
    let picture = if chosen.pointer {
        &scene.pointed
    } else {
        &scene.picture
    };
    let part = picture.part(chosen.area);
    part.ok_or_else(|| "Nothing to see there.".into())
}

/// What the bar and the keys change.
struct State {
    kind: Kind,
    /// Of the area that is dragged or moved.
    area: Option<Area>,
    /// The window and the screen that are meant.
    window: Option<usize>,
    screen: usize,
    from: Option<[i32; 2]>,
    delay: u8,
    pointer: bool,
    /// Scrolls through the whole page of a window or an area.
    page: bool,
    /// A picture can become a video, unless it was asked for the clipboard.
    can_record: bool,
    video: bool,
    /// The choices for a video. The microphone starts off every time.
    kept: Kept,
    microphone: bool,
}

impl State {
    fn new(scene: &Scene, purpose: For) -> Self {
        let at = |area: Option<Area>, all: &[Area]| {
            area.and_then(|area| all.iter().position(|known| *known == area))
        };
        let video = purpose == For::Video;
        let kept = Kept::load();
        let mut state = Self {
            kind: Kind::Area,
            area: None,
            window: at(scene.active, &scene.windows),
            screen: at(scene.here(), &scene.screens).unwrap_or(0),
            from: None,
            delay: 0,
            pointer: false,
            page: false,
            can_record: matches!(purpose, For::Picture | For::Video),
            video: false,
            kept,
            microphone: false,
        };
        if video {
            state.record(true);
        }
        state
    }

    /// Between picture and video.
    fn record(&mut self, video: bool) {
        self.video = video && self.can_record;
        if self.video {
            self.kind = match self.kept.kind {
                1 => Kind::Window,
                2 => Kind::Screen,
                _ => Kind::Area,
            };
        }
    }

    /// A whole screen has no page that could be scrolled.
    fn page(&self, scene: &Scene, area: Area) -> Option<Page> {
        let scrolls = self.page && !self.video && self.kind != Kind::Screen;
        let window = self.window.filter(|_| self.kind == Kind::Window);
        scrolls.then(|| Page {
            window: window.and_then(|at| scene.ids.get(at)).copied(),
            area: units(scene, area),
        })
    }

    fn pointer(&self) -> bool {
        if self.video {
            self.kept.pointer
        } else {
            self.pointer
        }
    }

    fn turn_pointer(&mut self) {
        if self.video {
            self.kept.pointer = !self.kept.pointer;
        } else {
            self.pointer = !self.pointer;
        }
    }

    /// What is recorded when this area is taken.
    fn choice(&self, scene: &Scene, area: Area) -> Choice {
        let units = units(scene, area);
        let target = match self.kind {
            Kind::Screen => Target::Screen(units),
            Kind::Window => match self.window.and_then(|at| scene.ids.get(at)) {
                Some(id) => Target::Window {
                    id: *id,
                    area: units,
                },
                None => Target::Area(units),
            },
            Kind::Area => Target::Area(units),
        };
        Choice {
            target,
            sound: self.kept.sound,
            microphone: self.microphone,
            pointer: self.kept.pointer,
        }
    }

    /// What is kept for the next video.
    fn keeping(&self) -> Kept {
        let kind = match self.kind {
            Kind::Area => 0,
            Kind::Window => 1,
            Kind::Screen => 2,
        };
        Kept { kind, ..self.kept }
    }

    /// The part that Enter takes.
    fn meant(&self, scene: &Scene) -> Option<Area> {
        match self.kind {
            Kind::Area => self.area,
            Kind::Window => scene.windows.get(self.window?).copied(),
            Kind::Screen => scene.screens.get(self.screen).copied(),
        }
    }

    /// Arrows move or resize the area, and go through windows and screens.
    fn arrow(&mut self, scene: &Scene, by: [i32; 2], resize: bool, fine: bool) {
        let back = by[0] + by[1] < 0;
        match self.kind {
            Kind::Window => self.window = choose::step(self.window, scene.windows.len(), back),
            Kind::Screen => {
                let next = choose::step(Some(self.screen), scene.screens.len(), back);
                self.screen = next.unwrap_or(0);
            }
            Kind::Area => {
                let step = if fine { 1 } else { 16 };
                let screen = scene.screens.get(self.screen).copied();
                let screen = screen.unwrap_or_else(|| scene.picture.whole());
                self.area = Some(match self.area {
                    // The first press only shows the area.
                    None => choose::start(screen),
                    Some(area) => {
                        let by = by.map(|way| way * step);
                        choose::nudged(area, by, resize, scene.picture.whole())
                    }
                });
            }
        }
    }
}

/// From pixels of the picture to the units that windows are placed in.
pub(super) fn units(scene: &Scene, area: Area) -> record::Area {
    let all = scene.units;
    let scale = f64::from((all[2] - all[0]).max(1)) / scene.picture.size[0].max(1) as f64;
    [0, 1, 2, 3].map(|side| (f64::from(area[side]) * scale).round() as i32 + all[side % 2])
}

/// Between points of the window and pixels of the picture.
#[derive(Clone, Copy)]
struct Fit {
    window: Rect,
    scale: f32,
}

impl Fit {
    fn new(window: Rect, picture: [usize; 2]) -> Self {
        let scale = picture[0] as f32 / window.width().max(1.);
        Self { window, scale }
    }

    fn pixel(self, at: Pos2) -> [i32; 2] {
        let at = (at - self.window.min) * self.scale;
        [at.x.round() as i32, at.y.round() as i32]
    }

    fn points(self, [left, top, right, bottom]: Area) -> Rect {
        let at = |x: i32, y: i32| self.window.min + egui::vec2(x as f32, y as f32) / self.scale;
        Rect::from_min_max(at(left, top), at(right, bottom))
    }
}

struct Picker {
    scene: Rc<Scene>,
    state: State,
    /// Without and with the pointer.
    textures: [TextureHandle; 2],
    chosen: Rc<RefCell<Option<Chosen>>>,
}

impl Picker {
    fn take(&self, ctx: &egui::Context, area: Option<Area>) {
        let whole = self.scene.picture.whole();
        let Some(area) = area.and_then(|area| choose::within(area, whole)) else {
            return;
        };
        let video = self.state.video.then(|| {
            self.state.keeping().save();
            self.state.choice(&self.scene, area)
        });
        *self.chosen.borrow_mut() = Some(Chosen {
            area,
            delay: self.state.delay,
            pointer: self.state.pointer,
            video,
            page: self.state.page(&self.scene, area),
        });
        close(ctx);
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let none = Modifiers::NONE;
        if pressed(ctx, none, Key::Escape) {
            return close(ctx);
        }
        for (key, kind) in [
            (Key::A, Kind::Area),
            (Key::W, Kind::Window),
            (Key::S, Kind::Screen),
        ] {
            if pressed(ctx, none, key) {
                self.state.kind = kind;
            }
        }
        if pressed(ctx, none, Key::P) {
            self.state.turn_pointer();
        }
        if pressed(ctx, none, Key::V) {
            self.state.record(!self.state.video);
        }
        if self.state.video {
            if pressed(ctx, none, Key::O) {
                self.state.kept.sound = !self.state.kept.sound;
            }
            if pressed(ctx, none, Key::M) {
                self.state.microphone = !self.state.microphone;
            }
        }
        if !self.state.video && pressed(ctx, none, Key::L) {
            self.state.page = !self.state.page;
        }
        if !self.state.video && pressed(ctx, none, Key::D) {
            let now = DELAYS.iter().position(|delay| *delay == self.state.delay);
            self.state.delay = DELAYS[(now.unwrap_or(0) + 1) % DELAYS.len()];
        }
        // A button of the bar that has the keyboard gets these itself.
        if busy(ctx) {
            return;
        }
        for (key, by) in [
            (Key::ArrowLeft, [-1, 0]),
            (Key::ArrowRight, [1, 0]),
            (Key::ArrowUp, [0, -1]),
            (Key::ArrowDown, [0, 1]),
        ] {
            let held = ctx.input(|input| input.modifiers);
            if pressed(ctx, held, key) {
                self.state.arrow(&self.scene, by, held.shift, held.ctrl);
            }
        }
        if pressed(ctx, none, Key::Enter) {
            self.take(ctx, self.state.meant(&self.scene));
        }
    }

    fn pointer(&mut self, ui: &egui::Ui, fit: Fit) {
        let sense = Sense::click_and_drag();
        let response = ui.interact(fit.window, ui.id().with("screen"), sense);
        ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        let moved = ui.input(|input| input.pointer.delta() != egui::Vec2::ZERO);
        let at = response.hover_pos().map(|at| fit.pixel(at));
        let state = &mut self.state;
        match (state.kind, at) {
            (Kind::Window, Some(at)) if moved || response.clicked() => {
                state.window = choose::at(&self.scene.windows, at);
            }
            (Kind::Screen, Some(at)) if moved || response.clicked() => {
                state.screen = choose::at(&self.scene.screens, at).unwrap_or(state.screen);
            }
            _ => {}
        }
        if state.kind != Kind::Area {
            if response.clicked() {
                let meant = state.meant(&self.scene);
                self.take(ui.ctx(), meant);
            }
            return;
        }
        let pressed_at = ui.input(|input| input.pointer.press_origin());
        if response.drag_started() {
            state.from = pressed_at.map(|at| fit.pixel(at));
        }
        let now = response.interact_pointer_pos().map(|at| fit.pixel(at));
        if let (Some(from), Some(now)) = (state.from, now) {
            state.area = Some(choose::dragged(from, now));
        }
        if response.drag_stopped() {
            state.from = None;
            let meant = state.meant(&self.scene);
            self.take(ui.ctx(), meant);
        }
    }

    fn paint(&self, ui: &egui::Ui, fit: Fit) {
        let texture = self.textures[usize::from(self.state.pointer())].id();
        let painter = ui.painter();
        let all = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        painter.image(texture, fit.window, all, Color32::WHITE);
        painter.rect_filled(fit.window, 0., DIMMED);
        let whole = self.scene.picture.whole();
        let meant = self.state.meant(&self.scene);
        let Some(area) = meant.and_then(|area| choose::within(area, whole)) else {
            return;
        };
        let place = fit.points(area);
        let size = self.scene.picture.size;
        let part = |x: i32, y: i32| pos2(x as f32 / size[0] as f32, y as f32 / size[1] as f32);
        let part = Rect::from_min_max(part(area[0], area[1]), part(area[2], area[3]));
        painter.image(texture, place, part, Color32::WHITE);
        let accent = wiz_ui::palette(ui.ctx()).accent;
        let edge = Stroke::new(2_f32, accent);
        painter.rect_stroke(place, 0., edge, StrokeKind::Outside);
        let text = format!("{} × {}", area[2] - area[0], area[3] - area[1]);
        let font = egui::FontId::proportional(13.);
        let text = painter.layout_no_wrap(text, font, Color32::WHITE);
        // Under the area, or inside of it at the lower edge of the screen.
        let below = place.left_bottom() + egui::vec2(0., 8.);
        let at = if below.y + text.size().y + 8. > fit.window.bottom() {
            place.left_bottom() + egui::vec2(8., -text.size().y - 10.)
        } else {
            below
        };
        let back = Rect::from_min_size(at, text.size()).expand2(egui::vec2(6., 3.));
        painter.rect_filled(back, 5., Color32::from_black_alpha(200));
        painter.galley(at, text, Color32::WHITE);
    }

    /// The bar at the top of the screen in use.
    fn bar(&mut self, ctx: &egui::Context, fit: Fit) {
        let screen = self.scene.here().unwrap_or(self.scene.picture.whole());
        let screen = fit.points(screen);
        let at = pos2(screen.center().x, screen.top() + 16.);
        egui::Area::new("bar".into())
            .pivot(egui::Align2::CENTER_TOP)
            .fixed_pos(at)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| self.choices(ui));
                });
            });
    }

    fn choices(&mut self, ui: &mut egui::Ui) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Default);
        if self.state.can_record {
            for (video, icon, name) in [
                (false, Icon::Image, "Picture"),
                (true, Icon::Video, "Video"),
            ] {
                let chosen = self.state.video == video;
                if ui.add(Button::tab(chosen, icon, name)).clicked() {
                    self.state.record(video);
                }
            }
            ui.separator();
        }
        for (kind, icon, name) in [
            (Kind::Area, Icon::Scan, "Area"),
            (Kind::Window, Icon::Application, "Window"),
            (Kind::Screen, Icon::Display, "Screen"),
        ] {
            let chosen = self.state.kind == kind;
            if ui.add(Button::tab(chosen, icon, name)).clicked() {
                self.state.kind = kind;
            }
        }
        ui.separator();
        if self.state.video {
            wiz_ui::checkbox(ui, &mut self.state.kept.sound, "Sound");
            wiz_ui::checkbox(ui, &mut self.state.microphone, "Microphone");
            wiz_ui::checkbox(ui, &mut self.state.kept.pointer, "Pointer");
        } else {
            ui.label("Delay");
            for delay in DELAYS {
                let chosen = self.state.delay == delay;
                let text = format!("{delay} s");
                if ui.selectable_label(chosen, text).clicked() {
                    self.state.delay = delay;
                }
            }
            ui.separator();
            wiz_ui::checkbox(ui, &mut self.state.pointer, "Pointer");
            ui.add_enabled_ui(self.state.kind != Kind::Screen, |ui| {
                wiz_ui::checkbox(ui, &mut self.state.page, "Whole page")
                    .on_hover_text("Scrolls down to the end and makes one long picture (L)");
            });
        }
        ui.separator();
        // Windows and screens are taken with a click, so the bar has no
        // button for that; with a delay it is the same.
        let close_it = Button::quiet(Icon::Close, "Close").icon_only();
        if ui.add(close_it).clicked() {
            close(ui.ctx());
        }
    }
}

impl eframe::App for Picker {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let fit = Fit::new(ui.max_rect(), self.scene.picture.size);
        self.keys(&ctx);
        self.pointer(ui, fit);
        self.paint(ui, fit);
        self.bar(&ctx, fit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene() -> Scene {
        let picture = Picture::new([60, 30], vec![0; 60 * 30 * 4]).unwrap();
        Scene {
            pointed: picture.clone(),
            picture,
            windows: vec![[1, 1, 9, 9], [0, 0, 30, 30]],
            ids: vec![7, 8],
            screens: vec![[0, 0, 30, 30], [30, 0, 60, 30]],
            active: Some([0, 0, 30, 30]),
            here: 1,
            units: [0, 0, 60, 30],
        }
    }

    #[test]
    fn the_keyboard_alone_chooses_each_kind() {
        let scene = scene();
        let mut state = State::new(&scene, For::Picture);
        assert_eq!(state.meant(&scene), None);
        state.arrow(&scene, [1, 0], false, false);
        assert_eq!(state.meant(&scene), Some([40, 10, 50, 20]));
        state.arrow(&scene, [1, 0], false, true);
        assert_eq!(state.meant(&scene), Some([41, 10, 51, 20]));
        state.arrow(&scene, [0, 1], true, false);
        assert_eq!(state.meant(&scene), Some([41, 10, 51, 30]));
        state.kind = Kind::Window;
        assert_eq!(state.meant(&scene), Some([0, 0, 30, 30]));
        state.arrow(&scene, [1, 0], false, false);
        assert_eq!(state.meant(&scene), Some([1, 1, 9, 9]));
        state.kind = Kind::Screen;
        assert_eq!(state.meant(&scene), Some([30, 0, 60, 30]));
    }

    #[test]
    fn a_whole_page_belongs_to_a_window_or_an_area() {
        let scene = scene();
        let mut state = State::new(&scene, For::Picture);
        assert!(state.page(&scene, [0, 0, 30, 30]).is_none());
        state.page = true;
        state.kind = Kind::Window;
        let page = state.page(&scene, [0, 0, 30, 30]).unwrap();
        assert_eq!((page.window, page.area), (Some(8), [0, 0, 30, 30]));
        // The window under a part of it is found by its place.
        state.kind = Kind::Area;
        let page = state.page(&scene, [2, 2, 8, 8]).unwrap();
        assert_eq!(page.window, None);
        assert_eq!(scene.window_at(page.area), Some(7));
        assert_eq!(scene.window_at([40, 0, 60, 30]), None);
        state.kind = Kind::Screen;
        assert!(state.page(&scene, [0, 0, 30, 30]).is_none());
    }

    #[test]
    fn a_video_takes_the_window_and_its_number() {
        let mut scene = scene();
        // The desktop counts in halves of the pixels, and starts left of 0.
        scene.units = [-10, 0, 20, 15];
        let mut state = State::new(&scene, For::Video);
        assert!(state.video && !state.microphone);
        state.kind = Kind::Window;
        let choice = state.choice(&scene, [0, 0, 30, 30]);
        let area = [-10, 0, 5, 15];
        assert_eq!(choice.target, Target::Window { id: 8, area });
        assert_eq!(state.keeping().kind, 1);
        state.kind = Kind::Screen;
        let choice = state.choice(&scene, [30, 0, 60, 30]);
        assert_eq!(choice.target, Target::Screen([5, 0, 20, 15]));
        // A picture for the clipboard cannot become a video.
        let mut copying = State::new(&scene, For::Clipboard);
        copying.record(true);
        assert!(!copying.video);
    }

    #[test]
    fn places_are_found_again_after_scaling() {
        let window = Rect::from_min_size(pos2(0., 0.), egui::vec2(30., 15.));
        let fit = Fit::new(window, [60, 30]);
        assert_eq!(fit.pixel(pos2(10., 5.)), [20, 10]);
        assert_eq!(fit.points([20, 10, 40, 20]).max, pos2(20., 10.));
    }
}
