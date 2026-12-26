//! The header and the line around a window, drawn with the code of our apps.

use std::{
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use egui::{
    Context, Event, PointerButton, Pos2, RawInput, Rect, TextureHandle, ViewportCommand, vec2,
};
use smithay::{
    backend::{allocator::Fourcc, renderer::element::memory::MemoryRenderBuffer},
    reexports::calloop::ping::Ping,
    utils::{Logical, Point, Rectangle, Size, Transform},
};
use wiz_ui::{Header, Product, header::HEIGHT, raster::Raster};

use crate::{
    edge::{self, Edge},
    icons,
    layout::LINE,
};

/// Everything a header shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub name: String,
    /// Names the icon.
    pub app: String,
    /// The width of the contents.
    pub width: i32,
    pub maximized: bool,
    pub active: bool,
    pub scale: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Move,
    Minimize,
    Maximize(bool),
    Close,
    /// Shows the layouts.
    Layouts,
}

/// So long the pointer rests on the maximize button before the layouts show.
const REST: Duration = Duration::from_millis(450);
/// Wakes the window manager when the person chose another look.
pub static WAKE: OnceLock<Ping> = OnceLock::new();

pub struct Frame {
    context: Context,
    raster: Raster,
    picture: MemoryRenderBuffer,
    /// The line in the lower corners, left and right, and what it was made for.
    corners: [MemoryRenderBuffer; 2],
    cornered: Option<(Edge, f32)>,
    size: [usize; 2],
    shown: Option<Look>,
    icon: Option<TextureHandle>,
    pointer: Option<Pos2>,
    /// Where the button went down, while it is held.
    held: Option<Pos2>,
    events: Vec<Event>,
    /// When the pointer has rested on the maximize button for long enough.
    rested: Option<Instant>,
    /// When egui wants to draw again, for a button that changes its color.
    again: Option<Instant>,
    /// egui wants to draw at once, also when nothing happened to the window.
    asked: Arc<AtomicBool>,
    start: Instant,
}

impl Frame {
    pub fn new() -> Self {
        let context = Context::default();
        let asked = Arc::<AtomicBool>::default();
        let ask = asked.clone();
        context.set_request_repaint_callback(move |wanted| {
            if wanted.delay.is_zero() && !ask.swap(true, Relaxed) {
                WAKE.get().inspect(|wake| wake.ping());
            }
        });
        wiz_ui::configure_product(&context, Product::ShellWiz);
        Self {
            context,
            raster: Raster::default(),
            picture: empty_picture(),
            corners: [empty_picture(), empty_picture()],
            cornered: None,
            size: [0; 2],
            shown: None,
            icon: None,
            pointer: None,
            held: None,
            events: Vec::new(),
            rested: None,
            again: None,
            asked,
            start: Instant::now(),
        }
    }

    pub fn picture(&self) -> &MemoryRenderBuffer {
        &self.picture
    }

    /// All of the picture, in its own pixels.
    pub fn whole(&self) -> Rectangle<f64, Logical> {
        Rectangle::from_size((self.size[0] as f64, self.size[1] as f64).into())
    }

    /// The line in the lower corners, left and right.
    pub fn corners(&self) -> &[MemoryRenderBuffer; 2] {
        &self.corners
    }

    /// The corners and the line that the person chose. A window that fills the
    /// screen has neither.
    pub fn edge(&self) -> Edge {
        let shown = self.shown.as_ref();
        let chosen = wiz_ui::theme::look(&self.context).frame;
        let active = shown.is_some_and(|shown| shown.active);
        let color = wiz_ui::window::outline(&wiz_ui::palette(&self.context), active);
        let filled = shown.is_some_and(|shown| shown.maximized);
        Edge {
            radius: if filled {
                0
            } else {
                chosen.corners.radius().into()
            },
            line: if filled {
                LINE
            } else {
                chosen.line.width() as i32
            },
            color: color.to_array(),
        }
    }

    /// The color of the line around the window.
    pub fn line(&self) -> [f32; 4] {
        self.edge().color.map(|part| f32::from(part) / 255.0)
    }

    /// The color of the places that are offered to a dragged window.
    pub fn accent(&self, alpha: f32) -> [f32; 4] {
        let color = wiz_ui::palette(&self.context).accent;
        // The graphics card wants the parts already multiplied.
        let part = |part: u8| f32::from(part) / 255.0 * alpha;
        [part(color.r()), part(color.g()), part(color.b()), alpha]
    }

    /// Where the pointer is, counted from the upper left corner of the frame.
    pub fn pointer_at(&mut self, at: Option<Pos2>) {
        if self.pointer != at {
            let was_over = self.over_maximize();
            self.pointer = at;
            if !self.over_maximize() {
                self.rested = None;
            } else if !was_over {
                self.rested = Some(Instant::now() + REST);
            }
            self.events
                .push(at.map_or(Event::PointerGone, Event::PointerMoved));
        }
    }

    fn over_maximize(&self) -> bool {
        let (Some(at), Some(shown)) = (self.pointer, &self.shown) else {
            return false;
        };
        let end = (shown.width + 2 * LINE) as f32 - wiz_ui::header::WINDOW_MARGIN;
        let button = wiz_ui::window::CONTROLS_WIDTH / 3.0;
        (end - 2.0 * button..end - button).contains(&at.x) && (8.0..HEIGHT - 8.0).contains(&at.y)
    }

    /// Whether the pointer is on the buttons of the window.
    pub fn over_buttons(&self) -> bool {
        let (Some(at), Some(shown)) = (self.pointer, &self.shown) else {
            return false;
        };
        let end = (shown.width + 2 * LINE) as f32 - wiz_ui::header::WINDOW_MARGIN;
        at.x >= end - wiz_ui::window::CONTROLS_WIDTH
    }

    /// The left button went down at the place of the pointer.
    pub fn press(&mut self) {
        self.rested = None;
        if let Some(at) = self.pointer {
            self.held = Some(at);
            self.button(at, true);
        }
    }

    /// Whether the left button went down here and is not up yet.
    pub fn held(&self) -> bool {
        self.held.is_some()
    }

    /// The left button is up again. Returns whether this header had it.
    pub fn release(&mut self) -> bool {
        let Some(at) = self.held.take() else {
            return false;
        };
        self.button(self.pointer.unwrap_or(at), false);
        true
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        self.events.push(Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }

    /// The moment this header wants to be drawn again.
    pub fn due(&self) -> Option<Instant> {
        self.again.into_iter().chain(self.rested).min()
    }

    /// Draws the header when something about it changed. Returns what its
    /// buttons ask for, and whether the picture is a new one.
    pub fn update(&mut self, look: &Look) -> (Vec<Command>, bool) {
        let now = Instant::now();
        if self.rested.is_some_and(|rested| rested <= now) {
            self.rested = None;
            let (mut commands, new) = self.update(look);
            commands.push(Command::Layouts);
            return (commands, new);
        }
        let same = self.shown.as_ref() == Some(look);
        let asked = self.asked.swap(false, Relaxed);
        let due = self.again.is_some_and(|again| again <= now);
        if same && self.events.is_empty() && !asked && !due {
            return (Vec::new(), false);
        }
        if self
            .shown
            .as_ref()
            .is_none_or(|shown| shown.app != look.app)
        {
            self.icon = icons::find(&look.app).map(|image| {
                self.context
                    .load_texture("app", image, egui::TextureOptions::LINEAR)
            });
        }
        self.shown = Some(look.clone());
        let points = vec2((look.width + 2 * LINE) as f32, HEIGHT);
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, points)),
            time: Some(now.duration_since(self.start).as_secs_f64()),
            events: std::mem::take(&mut self.events),
            focused: look.active,
            ..RawInput::default()
        };
        let id = input.viewport_id;
        let viewport = input.viewports.entry(id).or_default();
        viewport.maximized = Some(look.maximized);
        viewport.native_pixels_per_point = Some(look.scale);
        let icon = self.icon.clone();
        let output = self
            .context
            .run_ui(input, |ui| header(ui, look, icon.as_ref()));
        let mut commands = Vec::new();
        self.again = None;
        for viewport in output.viewport_output.into_values() {
            commands.extend(viewport.commands.into_iter().filter_map(command));
            // egui names a very long time when it needs nothing.
            self.again = now
                .checked_add(viewport.repaint_delay)
                .filter(|_| viewport.repaint_delay.as_secs() < 60);
        }
        self.raster.update(&output.textures_delta);
        let shapes = self.context.tessellate(output.shapes, look.scale);
        let size = [points.x, points.y].map(|side| (side * look.scale).round() as usize);
        self.paint(&shapes, size, look.scale);
        (commands, true)
    }

    fn paint(&mut self, shapes: &[egui::ClippedPrimitive], size: [usize; 2], scale: f32) {
        let edge = self.edge();
        let round = edge.pixels(scale);
        if self.cornered.replace((edge, scale)) != Some((edge, scale)) {
            for (right, corner) in self.corners.iter_mut().enumerate() {
                draw_corner(corner, edge, round, scale, right == 1);
            }
        }
        let pixels: Size<i32, smithay::utils::Buffer> = (size[0] as i32, size[1] as i32).into();
        let mut picture = self.picture.render();
        if size != self.size {
            picture.resize(pixels);
            self.size = size;
        }
        let raster = &self.raster;
        let whole = Rectangle::new(Point::default(), pixels);
        let drawn: Result<(), std::convert::Infallible> = picture.draw(|out| {
            raster.draw(out, size, scale, shapes);
            for (y, row) in out.chunks_exact_mut(size[0] * 4).take(round).enumerate() {
                for x in 0..round.min(size[0] / 2) {
                    for at in [x, size[0] - 1 - x] {
                        edge.cut(&mut row[at * 4..at * 4 + 4], (x, y), scale);
                    }
                }
            }
            Ok(vec![whole])
        });
        drawn.unwrap_or_else(|never| match never {});
        picture.update_opaque_regions(Some(edge::solid(pixels, round as i32)));
    }
}

fn draw_corner(corner: &mut MemoryRenderBuffer, edge: Edge, side: usize, scale: f32, right: bool) {
    if side == 0 {
        return;
    }
    let pixels: Size<i32, smithay::utils::Buffer> = (side as i32, side as i32).into();
    let mut picture = corner.render();
    picture.resize(pixels);
    let drawn: Result<(), std::convert::Infallible> = picture.draw(|out| {
        out.copy_from_slice(&edge.corner(side, scale, right));
        Ok(vec![Rectangle::from_size(pixels)])
    });
    drawn.unwrap_or_else(|never| match never {});
}

fn empty_picture() -> MemoryRenderBuffer {
    MemoryRenderBuffer::new(Fourcc::Argb8888, (1, 1), 1, Transform::Normal, None)
}

fn header(ui: &mut egui::Ui, look: &Look, icon: Option<&TextureHandle>) {
    let palette = wiz_ui::palette(ui.ctx());
    Header::for_app(&look.name, icon)
        .window()
        .show_inside(ui, |_| {});
    if !look.maximized {
        // The line of the sides goes on along the header.
        let area = ui.ctx().viewport_rect();
        let line = wiz_ui::window::outline(&palette, look.active);
        let chosen = wiz_ui::theme::look(ui.ctx()).frame;
        let (thick, radius) = (chosen.line.width(), f32::from(chosen.corners.radius()));
        let pen = egui::Stroke::new(thick, line);
        let half = thick / 2.0;
        // The corners get theirs when they are cut.
        let sides = egui::Rangef::new(area.top() + radius, area.bottom());
        let painter = ui.ctx().debug_painter();
        painter.hline(area.x_range().shrink(radius), area.top() + half, pen);
        painter.vline(area.left() + half, sides, pen);
        painter.vline(area.right() - half, sides, pen);
    }
}

fn command(command: ViewportCommand) -> Option<Command> {
    match command {
        ViewportCommand::StartDrag => Some(Command::Move),
        ViewportCommand::Minimized(true) => Some(Command::Minimize),
        ViewportCommand::Maximized(on) => Some(Command::Maximize(on)),
        ViewportCommand::Close => Some(Command::Close),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn look() -> Look {
        Look {
            name: "Notes".into(),
            app: String::new(),
            width: 700,
            maximized: false,
            active: true,
            scale: 1.0,
        }
    }

    /// Lets the areas inside of the header find their size.
    fn frame() -> Frame {
        let mut frame = Frame::new();
        frame.update(&look());
        frame.pointer_at(Some(pos2(300.0, 20.0)));
        frame.update(&look());
        frame
    }

    fn click(frame: &mut Frame, x: f32) -> Vec<Command> {
        let at = pos2(x, HEIGHT / 2.0);
        frame.pointer_at(Some(at));
        let mut commands = frame.update(&look()).0;
        frame.press();
        commands.extend(frame.update(&look()).0);
        assert!(frame.release());
        commands.extend(frame.update(&look()).0);
        commands
    }

    #[test]
    fn the_buttons_say_what_to_do() {
        let close = 702.0 - wiz_ui::header::WINDOW_MARGIN - 19.0;
        assert_eq!(click(&mut frame(), close), [Command::Close]);
        assert_eq!(click(&mut frame(), close - 40.0), [Command::Maximize(true)]);
        assert_eq!(click(&mut frame(), close - 80.0), [Command::Minimize]);
        assert_eq!(click(&mut frame(), 300.0), []);
    }

    #[test]
    fn resting_on_the_maximize_button_shows_the_layouts() {
        let mut frame = frame();
        let button = 702.0 - wiz_ui::header::WINDOW_MARGIN - 59.0;
        frame.pointer_at(Some(pos2(button, 26.0)));
        assert!(!frame.update(&look()).0.contains(&Command::Layouts));
        std::thread::sleep(REST);
        frame.pointer_at(Some(pos2(button + 1.0, 26.0)));
        assert_eq!(frame.update(&look()).0, [Command::Layouts]);
        assert_eq!(frame.update(&look()).0, [], "only once");
        // Not for one that passes by, or that is used.
        frame.pointer_at(Some(pos2(300.0, 26.0)));
        frame.pointer_at(Some(pos2(button, 26.0)));
        frame.press();
        std::thread::sleep(REST);
        assert_eq!(frame.update(&look()).0, []);
    }

    #[test]
    fn a_quick_move_out_of_the_header_moves_the_window() {
        let mut frame = frame();
        frame.press();
        assert!(frame.held());
        assert_eq!(frame.update(&look()).0, []);
        frame.pointer_at(Some(pos2(120.0, 400.0)));
        assert_eq!(frame.update(&look()).0, [Command::Move]);
        assert!(frame.release());
        assert!(!frame.held());
    }

    #[test]
    fn dragging_the_header_moves_the_window() {
        let mut frame = frame();
        frame.press();
        assert_eq!(frame.update(&look()).0, []);
        frame.pointer_at(Some(pos2(320.0, 24.0)));
        assert_eq!(frame.update(&look()).0, [Command::Move]);
    }

    #[test]
    fn nothing_is_drawn_while_nothing_changes() {
        let mut frame = frame();
        for _ in 0..50 {
            frame.update(&look());
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!frame.update(&look()).1);
        let other = Look {
            name: "Other".into(),
            ..look()
        };
        assert!(frame.update(&other).1);
    }

    #[test]
    fn the_picture_has_the_size_of_the_screen() {
        let mut frame = Frame::new();
        for scale in [1.0, 1.25, 1.5, 2.0] {
            frame.update(&Look { scale, ..look() });
            assert_eq!(
                frame.size,
                [702.0, HEIGHT].map(|side| (side * scale).round() as usize)
            );
        }
    }
}
