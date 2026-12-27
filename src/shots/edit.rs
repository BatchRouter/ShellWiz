//! The small window after a picture was taken: draw on it, copy it, save it.

use super::{
    marks::{Mark, RED, Tool},
    picture::Picture,
    save,
    window::{self, HEADER, close, pressed},
};
use eframe::egui::{self, Color32, Key, Modifiers, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    thread::JoinHandle,
};
use wiz_ui::{Button, Icon};

#[path = "letters.rs"]
mod letters;

const TOOLS: [(Tool, Key, &str); 6] = [
    (Tool::Pen, Key::P, "Pen"),
    (Tool::Box, Key::B, "Box"),
    (Tool::Arrow, Key::A, "Arrow"),
    (Tool::Text, Key::T, "Text"),
    (Tool::Blur, Key::U, "Blur"),
    (Tool::Cover, Key::C, "Cover"),
];

/// `said` is a sentence about the picture that was taken.
pub fn run(picture: Picture, said: String) -> Result<(), String> {
    let scale = crate::native::dpi();
    let size = vec2(picture.size[0] as f32, picture.size[1] as f32) / scale;
    let size = (size + vec2(32., 110.)).clamp(vec2(1120., 420.), vec2(1180., 760.));
    let viewport = egui::ViewportBuilder::default()
        .with_title("Screenshot")
        .with_inner_size(size + vec2(0., HEADER))
        .with_min_inner_size([620., 360. + HEADER]);
    window::open("Screenshot", viewport, false, |_| {
        let editor = Editor::new(picture);
        *editor.said.lock().unwrap_or_else(PoisonError::into_inner) = said;
        Box::new(editor)
    })
}

/// A picture that is this much taller than its place is made as wide as the
/// place, and scrolls.
const LONG: f32 = 2.;

/// What the person is busy with besides drawing.
enum Asking {
    Nothing,
    /// Letters for this place of the picture.
    Words([i32; 2], String),
    SaveAs(String),
}

struct Editor {
    taken: Picture,
    marks: Vec<Mark>,
    /// The picture with all marks, which is what gets copied and saved.
    shown: Arc<Picture>,
    texture: Option<egui::TextureHandle>,
    /// How far a long picture is scrolled, in points.
    scrolled: f32,
    tool: Tool,
    /// The places of the drag that goes on.
    path: Vec<[i32; 2]>,
    asking: Asking,
    said: Arc<Mutex<String>>,
    /// Saving and copying that still go on.
    jobs: Vec<JoinHandle<()>>,
}

/// Closing right after Save or Copy must not lose the picture.
impl Drop for Editor {
    fn drop(&mut self) {
        for job in self.jobs.drain(..) {
            let _ = job.join();
        }
    }
}

impl Editor {
    fn new(taken: Picture) -> Self {
        Self {
            shown: Arc::new(taken.clone()),
            taken,
            marks: Vec::new(),
            texture: None,
            scrolled: 0.,
            tool: Tool::default(),
            path: Vec::new(),
            asking: Asking::Nothing,
            said: Arc::default(),
            jobs: Vec::new(),
        }
    }

    fn add(&mut self, mark: Mark) {
        mark.draw(Arc::make_mut(&mut self.shown));
        self.marks.push(mark);
        self.texture = None;
    }

    fn undo(&mut self) {
        if self.marks.pop().is_none() {
            return;
        }
        let mut again = self.taken.clone();
        for mark in &self.marks {
            mark.draw(&mut again);
        }
        self.shown = Arc::new(again);
        self.texture = None;
    }

    /// Does something with the picture away from the drawing of the window.
    fn work(
        &mut self,
        ctx: &egui::Context,
        job: impl FnOnce(&Picture) -> Result<String, String> + Send + 'static,
    ) {
        let (picture, said, ctx) = (Arc::clone(&self.shown), Arc::clone(&self.said), ctx.clone());
        let job = std::thread::spawn(move || {
            let sentence = job(&picture).unwrap_or_else(|error| error);
            *said.lock().unwrap_or_else(PoisonError::into_inner) = sentence;
            ctx.request_repaint();
        });
        self.jobs.push(job);
    }

    fn copy(&mut self, ctx: &egui::Context) {
        self.work(ctx, |picture| {
            super::copy(picture).map(|()| "Copied.".to_owned())
        });
    }

    fn save(&mut self, ctx: &egui::Context, wanted: PathBuf) {
        self.work(ctx, move |picture| {
            let path = save::write_new(&wanted, &picture.png()?)?;
            Ok(format!("Saved as {}", path.display()))
        });
    }

    fn keep(&self, ctx: &egui::Context) {
        match super::pass_on("float", &self.shown) {
            Ok(()) => close(ctx),
            Err(error) => *self.said.lock().unwrap_or_else(PoisonError::into_inner) = error,
        }
    }

    /// What is covered or blurred here stays unread.
    fn words(&self) {
        if let Err(error) = super::pass_on("words", &self.shown) {
            *self.said.lock().unwrap_or_else(PoisonError::into_inner) = error;
        }
    }

    fn new_path() -> PathBuf {
        save::folder().join(save::name(shellwiz::native::local_time()))
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if pressed(ctx, Modifiers::NONE, Key::Escape) {
            match self.asking {
                Asking::Nothing => close(ctx),
                _ => self.asking = Asking::Nothing,
            }
            return;
        }
        // A field with text keeps its own keys.
        if !matches!(self.asking, Asking::Nothing) {
            return;
        }
        let copy = ctx.input(|input| input.events.iter().any(|e| matches!(e, egui::Event::Copy)));
        if copy {
            self.copy(ctx);
        }
        if pressed(ctx, Modifiers::COMMAND, Key::Z) {
            self.undo();
        }
        // The one with Shift first, because the other would take it too.
        if pressed(ctx, Modifiers::COMMAND | Modifiers::SHIFT, Key::S) {
            self.asking = Asking::SaveAs(Self::new_path().display().to_string());
        }
        if pressed(ctx, Modifiers::COMMAND, Key::S) {
            self.save(ctx, Self::new_path());
        }
        if pressed(ctx, Modifiers::NONE, Key::K) {
            self.keep(ctx);
        }
        if pressed(ctx, Modifiers::NONE, Key::R) {
            self.words();
        }
        for (tool, key, _) in TOOLS {
            if pressed(ctx, Modifiers::NONE, key) {
                self.tool = tool;
            }
        }
    }

    fn bar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        ui.horizontal_wrapped(|ui| {
            for (tool, _, name) in TOOLS {
                if ui.selectable_label(self.tool == tool, name).clicked() {
                    self.tool = tool;
                }
            }
            ui.separator();
            let undo = Button::quiet(Icon::Back, "Undo");
            if ui.add_enabled(!self.marks.is_empty(), undo).clicked() {
                self.undo();
            }
            if ui.add(Button::primary(Icon::Copy, "Copy")).clicked() {
                self.copy(&ctx);
            }
            if ui.add(Button::secondary(Icon::Check, "Save")).clicked() {
                self.save(&ctx, Self::new_path());
            }
            if ui.add(Button::quiet(Icon::Folder, "Save as")).clicked() {
                self.asking = Asking::SaveAs(Self::new_path().display().to_string());
            }
            if ui.add(Button::quiet(Icon::Text, "Read words")).clicked() {
                self.words();
            }
            if ui
                .add(Button::quiet(Icon::View, "Keep on screen"))
                .clicked()
            {
                self.keep(&ctx);
            }
        });
        self.question(ui);
    }

    /// The line for letters or for the name of a file.
    fn question(&mut self, ui: &mut egui::Ui) {
        let (label, text) = match &mut self.asking {
            Asking::Nothing => return,
            Asking::Words(_, text) => ("Text", text),
            Asking::SaveAs(text) => ("Save as", text),
        };
        let entered = ui
            .horizontal(|ui| {
                ui.label(label);
                let field = wiz_ui::text_edit(ui, text).desired_width(f32::INFINITY);
                let response = ui.add(field);
                let entered =
                    response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                if !entered {
                    response.request_focus();
                }
                entered
            })
            .inner;
        if !entered {
            return;
        }
        match std::mem::replace(&mut self.asking, Asking::Nothing) {
            Asking::Words(at, text) => {
                let size = (self.shown.size[0] as f32 / 50.).clamp(18., 60.);
                if let Some(mark) = letters::mark(ui.ctx(), at, &text, size) {
                    self.add(mark);
                }
            }
            Asking::SaveAs(text) => {
                let ctx = ui.ctx().clone();
                self.save(&ctx, named(text.trim()));
            }
            Asking::Nothing => {}
        }
    }

    /// Where the picture is. `points` is its full size.
    fn place(&mut self, ui: &egui::Ui, room: Rect, points: egui::Vec2) -> Rect {
        let (across, down) = (room.width() / points.x, room.height() / points.y);
        if across.min(1.) < down * LONG {
            let zoom = across.min(down).min(1.);
            return Rect::from_center_size(room.center(), points * zoom);
        }
        let size = points * across.min(1.);
        let page = room.height() * 0.9;
        let (wheel, keys) = ui.input(|input| {
            let pressed = |key| input.num_presses(key) as f32;
            let keys = pressed(egui::Key::PageDown) - pressed(egui::Key::PageUp);
            let ends = pressed(egui::Key::End) - pressed(egui::Key::Home);
            (input.smooth_scroll_delta.y, keys * page + ends * size.y)
        });
        let typing = matches!(self.asking, Asking::Words(..) | Asking::SaveAs(_));
        let by = if typing { 0. } else { keys - wheel };
        self.scrolled = (self.scrolled + by).clamp(0., size.y - room.height());
        let top = room.center_top() + vec2(0., size.y / 2. - self.scrolled);
        Rect::from_center_size(top, size)
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let room = ui.available_rect_before_wrap();
        let size = vec2(self.shown.size[0] as f32, self.shown.size[1] as f32);
        let points = size / ui.ctx().pixels_per_point();
        let place = self.place(ui, room, points);
        let texture = self.texture.get_or_insert_with(|| {
            let options = egui::TextureOptions::LINEAR;
            let side = ui.input(|input| input.max_texture_side);
            ui.ctx()
                .load_texture("picture", self.shown.image_within(side), options)
        });
        let all = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        let painter = ui.painter().with_clip_rect(room);
        painter.image(texture.id(), place, all, Color32::WHITE);
        if place.height() > room.height() {
            // Where one is in a long picture.
            let part = room.height() / place.height();
            let top = room.top() + self.scrolled * part;
            let bar = Rect::from_min_size(
                egui::pos2(room.right() - 6., top),
                vec2(4., room.height() * part),
            );
            painter.rect_filled(bar, 2., wiz_ui::palette(ui.ctx()).muted);
        }
        let seen = place.intersect(room);
        let response = ui.interact(seen, ui.id().with("canvas"), Sense::click_and_drag());
        ui.ctx().set_cursor_icon(if response.hovered() {
            egui::CursorIcon::Crosshair
        } else {
            egui::CursorIcon::Default
        });
        let scale = size.x / place.width();
        let pixel = |at: egui::Pos2| {
            let at = (at.clamp(place.min, place.max) - place.min) * scale;
            [at.x.round() as i32, at.y.round() as i32]
        };
        let now = response.interact_pointer_pos().map(pixel);
        if self.tool == Tool::Text {
            if response.clicked()
                && let Some(at) = now
            {
                self.asking = Asking::Words(at, String::new());
            }
            return;
        }
        let pressed_at = ui.input(|input| input.pointer.press_origin());
        if response.drag_started() {
            self.path = pressed_at.map(pixel).into_iter().collect();
        }
        if response.dragged()
            && let Some(now) = now
            && self.path.last() != Some(&now)
        {
            self.path.push(now);
        }
        if response.drag_stopped() {
            if let Some(mark) = Mark::of(self.tool, &self.path) {
                self.add(mark);
            }
            self.path.clear();
        } else if response.clicked()
            && let Some(at) = now
            && let Some(mark) = Mark::of(self.tool, &[at])
        {
            self.add(mark);
        }
        let points = |at: &[i32; 2]| place.min + vec2(at[0] as f32, at[1] as f32) / scale;
        preview(ui.painter(), self.tool, &self.path, points);
    }
}

/// A light sketch of what the drag will make, until it is let go.
fn preview(
    painter: &egui::Painter,
    tool: Tool,
    path: &[[i32; 2]],
    points: impl Fn(&[i32; 2]) -> egui::Pos2,
) {
    let (Some(from), Some(to)) = (path.first(), path.last()) else {
        return;
    };
    let line = Stroke::new(3_f32, Color32::from_rgb(RED[0], RED[1], RED[2]));
    let area = Rect::from_two_pos(points(from), points(to));
    match tool {
        Tool::Pen => {
            painter.line(path.iter().map(points).collect(), line);
        }
        Tool::Arrow => {
            painter.line_segment([points(from), points(to)], line);
        }
        Tool::Box => {
            painter.rect_stroke(area, 0., line, StrokeKind::Middle);
        }
        Tool::Blur | Tool::Cover => {
            painter.rect_filled(area, 0., Color32::from_black_alpha(150));
        }
        Tool::Text => {}
    }
}

/// A name without a folder goes to the folder for screenshots.
fn named(text: &str) -> PathBuf {
    if text.is_empty() {
        return Editor::new_path();
    }
    let mut path = save::folder().join(text);
    if path.extension().is_none_or(|ending| ending != "png") {
        let mut name = path.into_os_string();
        name.push(".png");
        path = name.into();
    }
    path
}

impl eframe::App for Editor {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.keys(&ctx);
        let colors = wiz_ui::palette(&ctx);
        ui.painter().rect_filled(ui.max_rect(), 0., colors.bg);
        egui::Frame::new().inner_margin(10).show(ui, |ui| {
            self.bar(ui);
            let said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
            if !said.is_empty() {
                ui.label(said.as_str());
            }
            drop(said);
            ui.add_space(6.);
            self.canvas(ui);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_can_be_taken_back() {
        let taken = Picture::new([40, 40], vec![255; 6400]).unwrap();
        let mut editor = Editor::new(taken.clone());
        editor.add(Mark::Cover([0, 0, 10, 10]));
        editor.add(Mark::Cover([20, 20, 30, 30]));
        editor.undo();
        assert_ne!(editor.shown.at(1, 1), taken.at(1, 1));
        assert_eq!(editor.shown.at(25, 25), taken.at(25, 25));
        editor.undo();
        editor.undo();
        assert_eq!(*editor.shown, taken);
    }

    #[test]
    fn a_name_ends_with_png() {
        assert_eq!(named("/a/b"), PathBuf::from("/a/b.png"));
        assert_eq!(named("/a/b.png"), PathBuf::from("/a/b.png"));
        assert_eq!(named("note"), save::folder().join("note.png"));
    }
}
