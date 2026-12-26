//! Small drawings of the desktop that show what an option does. They are drawn
//! from the options themselves, so a picture always fits what will happen.
#[cfg(not(windows))]
mod dock;
#[cfg(target_os = "linux")]
mod icons;
#[cfg(target_os = "linux")]
mod scenes;
mod sizes;
#[cfg(target_os = "linux")]
mod taskbar;
pub use sizes::{letters, rows, window};

use crate::{
    art, desktop,
    model::{Appearance, BarSize, Grouping, HideBar, Launcher, SearchStyle, StartSize},
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, Mesh, Painter, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2,
    vec2,
};
use wiz_ui::{Palette, fonts, palette::blend};

#[cfg(target_os = "linux")]
pub use icons::choice;
#[cfg(target_os = "linux")]
pub use scenes::Scene;

/// The part of the desktop that the option is about. It has the accent color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Start,
    /// Start or the launcher, open.
    Apps,
    Search,
    Pins,
    Row,
    Date,
    Clock,
    Files,
    Shortcuts,
    Load,
    Storage,
    Calendar,
    /// How high the taskbar is.
    Height,
    /// The taskbar leaving the screen.
    Hide,
    /// Buttons with names.
    Names,
    /// The corners that do something.
    #[cfg(any(target_os = "linux", windows))]
    Corners,
    /// The edge and the shape of the taskbar.
    #[cfg(not(windows))]
    Dock,
    /// Size, order and stacks of the desktop icons.
    #[cfg(target_os = "linux")]
    Icons,
    /// Only one window shows.
    #[cfg(target_os = "linux")]
    Peek,
    /// The taskbars of two displays.
    #[cfg(target_os = "linux")]
    Displays,
}

/// The size of the drawing before it is scaled to its place.
const SCREEN: Vec2 = vec2(160.0, 96.0);
/// The height of the taskbar in the drawing.
fn bar_height(look: &Appearance) -> f32 {
    match look.bar_size {
        BarSize::Compact => 10.0,
        BarSize::Normal => 13.0,
        BarSize::Large => 17.0,
    }
}

/// Whether the picture shows the bar gone. Where it is about something on the
/// bar, the bar stays.
fn gone(look: &Appearance, part: Part) -> bool {
    let about_the_desktop = matches!(
        part,
        Part::Hide
            | Part::Files
            | Part::Shortcuts
            | Part::Clock
            | Part::Load
            | Part::Storage
            | Part::Calendar
    );
    about_the_desktop && look.hide_bar != HideBar::Never && !cfg!(windows)
}

struct Pen<'a> {
    painter: &'a Painter,
    place: Rect,
    colors: Palette,
    part: Part,
}

impl Pen<'_> {
    fn scale(&self) -> f32 {
        self.place.width() / SCREEN.x
    }

    fn at(&self, x: f32, y: f32) -> Pos2 {
        self.place.min + vec2(x, y) * self.scale()
    }

    fn rect(&self, x: f32, y: f32, width: f32, height: f32) -> Rect {
        Rect::from_min_size(self.at(x, y), vec2(width, height) * self.scale())
    }

    /// The accent color for what the option is about, and a calm one else.
    fn ink(&self, part: Part) -> Color32 {
        if part == self.part {
            self.colors.accent
        } else {
            blend(self.colors.panel, self.colors.muted, 0.55)
        }
    }

    fn fill(&self, (x, y, width, height): (f32, f32, f32, f32), radius: f32, color: Color32) {
        let radius = CornerRadius::same((radius * self.scale()).round() as u8);
        self.painter
            .rect_filled(self.rect(x, y, width, height), radius, color);
    }

    /// A panel or a widget.
    fn card(&self, (x, y, width, height): (f32, f32, f32, f32), radius: f32, part: Part) {
        self.fill((x, y, width, height), radius, self.colors.panel);
        let line = if part == self.part {
            self.colors.accent
        } else {
            self.colors.line
        };
        self.painter.rect_stroke(
            self.rect(x, y, width, height),
            CornerRadius::same((radius * self.scale()).round() as u8),
            Stroke::new(1.0_f32, line),
            StrokeKind::Inside,
        );
    }

    fn background(&self, ground: Ground) {
        let accent = match ground {
            Ground::Theme => self.colors.accent,
            Ground::Shades(color) => color,
            #[cfg(target_os = "linux")]
            Ground::Plain(color) => {
                self.painter.rect_filled(self.place, 0.0, color);
                return;
            }
            #[cfg(target_os = "linux")]
            Ground::Picture(texture) => {
                let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                self.painter
                    .image(texture, self.place, whole, Color32::WHITE);
                return;
            }
        };
        let (top, bottom) = (
            blend(self.colors.bg, accent, 0.24),
            blend(self.colors.bg, accent, 0.06),
        );
        let mut mesh = Mesh::default();
        let place = self.place;
        for (corner, color) in [
            (place.left_top(), top),
            (place.right_top(), blend(top, bottom, 0.5)),
            (place.right_bottom(), bottom),
            (place.left_bottom(), blend(top, bottom, 0.5)),
        ] {
            mesh.colored_vertex(corner, color);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        self.painter.add(egui::Shape::mesh(mesh));
    }

    /// The taskbar. Returns where its row of apps starts.
    fn bar(&self, look: &Appearance) -> f32 {
        let height = bar_height(look);
        let top = SCREEN.y - height;
        self.fill((0.0, top, SCREEN.x, height), 0.0, self.colors.bg);
        let line = if self.part == Part::Height {
            Stroke::new(1.5_f32, self.colors.accent)
        } else {
            Stroke::new(1.0_f32, self.colors.line)
        };
        self.painter
            .hline(self.place.x_range(), self.at(0.0, top).y, line);
        // Everything on the bar sits around its middle and grows with it.
        let middle = top + height * 0.5;
        let icon = (height * 0.5).round() - 0.5;
        let start = if look.start_button { icon + 4.0 } else { 0.0 };
        let search = match look.search {
            SearchStyle::Box => 26.0,
            SearchStyle::Icon => 10.0,
            SearchStyle::Hidden => 0.0,
        };
        // The picture of the names needs its room for them.
        let names = self.part == Part::Names;
        let search = if names { 0.0 } else { search };
        let pins = if look.show_pins && !names { 2 } else { 0 };
        let open = open_apps(look);
        let width = start + search + pins as f32 * (icon + 3.0) + open.0 as f32 * (open.1 + 3.0);
        let mut x = if look.left {
            4.0
        } else {
            (SCREEN.x - width) * 0.5
        };
        let first = x;
        if self.part == Part::Row {
            let frame = (x - 2.0, top + 1.0, width + 2.0, height - 2.0);
            self.fill(frame, 3.0, blend(self.colors.bg, self.colors.accent, 0.3));
        }
        if look.start_button {
            let size = icon + 2.0;
            let mark = self.rect(x, middle - size * 0.5, size, size);
            if self.part == Part::Start {
                let color = blend(self.colors.bg, self.colors.accent, 0.4);
                let frame = (x - 1.0, middle - size * 0.5 - 1.0, size + 2.0, size + 2.0);
                self.fill(frame, 2.5, color);
            }
            art::start_mark(self.painter, mark.shrink(self.scale()), look.start_mark);
            x += start;
        }
        let ink = self.ink(Part::Search);
        match look.search {
            _ if names => {}
            SearchStyle::Box => {
                self.fill((x, middle - 3.5, 23.0, 6.0), 3.0, self.colors.surface);
                let rect = self.rect(x, middle - 3.5, 23.0, 6.0);
                let radius = CornerRadius::same((3.0 * self.scale()).round() as u8);
                let line = Stroke::new(1.0_f32, ink);
                self.painter
                    .rect_stroke(rect, radius, line, StrokeKind::Inside);
                self.glass(x + 4.0, middle - 0.5, ink);
            }
            SearchStyle::Icon => self.glass(x + 4.0, middle - 0.5, ink),
            SearchStyle::Hidden => {}
        }
        x += search;
        let calm = blend(self.colors.panel, self.colors.muted, 0.7);
        let square = (x, middle - icon * 0.5 - 0.5, icon, icon);
        for index in 0..pins {
            let color = if self.part == Part::Pins {
                self.colors.accent
            } else {
                calm
            };
            let place = (square.0 + index as f32 * (icon + 3.0), square.1, icon, icon);
            self.fill(place, 1.5, color);
        }
        x += pins as f32 * (icon + 3.0);
        let (count, wide) = open;
        for _ in 0..count {
            if look.group_windows == Grouping::Always {
                self.fill((x, square.1, icon, icon), 1.5, calm);
            } else {
                let button = (x, top + 1.5, wide, height - 3.0);
                self.fill(button, 2.0, self.colors.surface);
                self.fill((x + 1.5, square.1, icon, icon), 1.5, calm);
                let name = wide - icon - 5.0;
                self.line_of_text(x + icon + 3.0, middle - 1.5, name, self.ink(Part::Names));
            }
            let under = (x + (wide - 3.0) * 0.5, top + height - 2.3, 3.0, 1.0);
            self.fill(under, 0.5, self.colors.text);
            x += wide + 3.0;
        }
        let ink = self.ink(Part::Date);
        // A low bar has no room for the date.
        if look.show_date && look.bar_size != BarSize::Compact {
            self.fill((139.0, middle - 3.3, 16.0, 2.2), 1.0, self.colors.muted);
            self.fill((142.0, middle + 0.5, 13.0, 1.8), 0.9, ink);
        } else {
            self.fill((139.0, middle - 1.5, 16.0, 2.2), 1.0, self.colors.muted);
        }
        first
    }

    /// Where a hidden bar was: its outline, the edge that brings it back and,
    /// when only that hides it, the window that did.
    fn hidden_bar(&self, look: &Appearance) {
        let height = bar_height(look);
        let top = SCREEN.y - height;
        if look.hide_bar == HideBar::Covered {
            let window = (18.0, 14.0, SCREEN.x - 36.0, SCREEN.y - 17.0);
            self.card(window, 3.0, Part::Apps);
            self.line_of_text(24.0, 19.0, 30.0, self.colors.muted);
        }
        let outline = self.rect(1.0, top, SCREEN.x - 2.0, height - 2.0);
        let dashes = egui::Shape::dashed_line(
            &[
                outline.left_top(),
                outline.right_top(),
                outline.right_bottom(),
                outline.left_bottom(),
                outline.left_top(),
            ],
            Stroke::new(1.0_f32, self.colors.muted),
            3.0 * self.scale(),
            2.0 * self.scale(),
        );
        self.painter.extend(dashes);
        let edge = (0.0, SCREEN.y - 2.0, SCREEN.x, 2.0);
        self.fill(edge, 0.0, self.ink(Part::Hide));
    }

    #[cfg(any(target_os = "linux", windows))]
    fn corners(&self, look: &Appearance) {
        let place = self.place;
        let corners = [
            place.left_top(),
            place.right_top(),
            place.left_bottom(),
            place.right_bottom(),
        ];
        for (at, starts) in corners.into_iter().zip(crate::corners::chosen(look)) {
            if starts.0.is_some() {
                let glow = self.colors.accent.gamma_multiply(0.3);
                self.painter.circle_filled(at, 13.0 * self.scale(), glow);
                let radius = 7.0 * self.scale();
                self.painter.circle_filled(at, radius, self.colors.accent);
            } else {
                let calm = Stroke::new(1.0_f32, self.colors.muted);
                self.painter.circle_stroke(at, 7.0 * self.scale(), calm);
            }
        }
    }

    fn glass(&self, x: f32, y: f32, color: Color32) {
        let line = Stroke::new((0.9 * self.scale()).max(1.0), color);
        let center = self.at(x, y);
        let radius = 1.5 * self.scale();
        self.painter.circle_stroke(center, radius, line);
        let handle = Vec2::splat(radius * 0.75);
        self.painter
            .line_segment([center + handle, center + handle * 2.0], line);
    }

    fn line_of_text(&self, x: f32, y: f32, width: f32, color: Color32) {
        self.fill((x, y, width, 2.0), 1.0, color);
    }

    /// Start above the taskbar, with its apps.
    fn start(&self, first: f32, look: &Appearance) {
        let full = look.start_size == StartSize::Full;
        let (width, height, columns, rows) = match look.start_size {
            StartSize::Compact => (40.0, 48.0, 3, 2),
            StartSize::Normal => (58.0, 60.0, 4, 3),
            StartSize::Full => (SCREEN.x, SCREEN.y - bar_height(look), 6, 3),
        };
        let x = if full {
            0.0
        } else if look.left {
            first
        } else {
            (SCREEN.x - width) * 0.5
        };
        let y = if full {
            0.0
        } else {
            SCREEN.y - bar_height(look) - 4.0 - height
        };
        self.card(
            (x, y, width, height),
            if full { 0.0 } else { 4.0 },
            Part::Apps,
        );
        let search = if full { 60.0 } else { width - 10.0 };
        let middle = x + width * 0.5;
        self.fill(
            (middle - search * 0.5, y + 5.0, search, 7.0),
            3.5,
            self.colors.bg,
        );
        self.glass(middle - search * 0.5 + 4.5, y + 8.5, self.colors.accent);
        let (pitch, side) = if full { (17.0, 11.0) } else { (12.0, 8.0) };
        let left = middle - (columns as f32 * pitch - (pitch - side)) * 0.5;
        for index in 0..columns * rows {
            let (column, row) = ((index % columns) as f32, (index / columns) as f32);
            let down = if full { 21.0 } else { 17.0 };
            let place = (
                left + column * pitch,
                y + down + row * (side + 3.0),
                side,
                side,
            );
            self.fill(place, 2.0, self.app(index));
        }
        if look.start_size != StartSize::Compact {
            let line = if full { left } else { x + 6.0 };
            self.line_of_text(line, y + height - 6.0, 14.0, self.ink(Part::Row));
        }
    }

    /// The launcher in the middle, with a few results.
    fn launcher(&self) {
        let (width, height) = (92.0, 52.0);
        let (x, y) = ((SCREEN.x - width) * 0.5, 14.0);
        self.card((x, y, width, height), 4.0, Part::Apps);
        self.glass(x + 8.0, y + 7.0, self.colors.accent);
        self.line_of_text(x + 14.0, y + 6.0, 22.0, self.colors.text);
        let line = Stroke::new(1.0_f32, self.colors.line);
        let under = self.at(0.0, y + 14.0).y;
        let across = egui::Rangef::new(self.at(x, 0.0).x, self.at(x + width, 0.0).x);
        self.painter.hline(across, under, line);
        for row in 0..3 {
            let top = y + 17.0 + row as f32 * 11.0;
            if row == 0 {
                self.fill((x + 4.0, top, width - 8.0, 10.0), 2.5, self.colors.active);
            }
            self.fill((x + 7.0, top + 2.0, 6.0, 6.0), 1.5, self.app(row));
            let width = [30.0, 40.0, 25.0][row];
            self.line_of_text(x + 17.0, top + 4.0, width, self.ink(Part::Row));
        }
    }

    fn app(&self, index: usize) -> Color32 {
        let colors = [
            self.colors.accent,
            blend(self.colors.accent, self.colors.text, 0.5),
            blend(self.colors.accent, self.colors.bg, 0.45),
        ];
        colors[index % colors.len()]
    }

    fn widgets(&self, look: &Appearance) {
        if look.desktop_clock {
            let color = if self.part == Part::Clock {
                self.colors.accent
            } else {
                blend(self.colors.panel, self.colors.text, 0.75)
            };
            let size = 13.0 * self.scale() / crate::sizes::text(self.painter.ctx());
            let font = fonts::font(self.painter.ctx(), size, fonts::HEADING);
            let at = self.at(SCREEN.x - 7.0, 5.0);
            self.painter
                .text(at, Align2::RIGHT_TOP, "10:30", font, color);
        }
        let mut icons = 0;
        for (shown, part, count) in [
            (look.desktop_files, Part::Files, 3),
            (look.desktop_shortcuts, Part::Shortcuts, 3),
        ] {
            for _ in 0..if shown { count } else { 0 } {
                let (column, row) = ((icons / 3) as f32, (icons % 3) as f32);
                let (x, y) = (8.0 + column * 17.0, 8.0 + row * 18.0);
                self.fill((x, y, 9.0, 8.0), 2.0, self.ink(part));
                self.line_of_text(x - 1.0, y + 10.0, 11.0, self.colors.muted);
                icons += 1;
            }
        }
        // Widgets stand on the taskbar's end and pile up.
        let mut bottom = SCREEN.y - bar_height(look) - 5.0;
        let mut card = |part, height: f32| {
            bottom -= height;
            let place = (SCREEN.x - 47.0, bottom, 40.0, height);
            self.card(place, 3.0, part);
            bottom -= 3.0;
            (place.0 + 4.0, place.1)
        };
        if look.storage {
            let (x, y) = card(Part::Storage, 13.0);
            for (row, part) in [(0.0, 0.7), (1.0, 0.4)] {
                let y = y + 3.5 + row * 4.0;
                self.line_of_text(x, y, 32.0, self.colors.surface);
                self.line_of_text(x, y, 32.0 * part, self.ink(Part::Storage));
            }
        }
        if look.desktop_system {
            let (x, y) = card(Part::Load, 17.0);
            let heights = [3.0, 5.0, 4.0, 8.0, 6.0, 10.0, 7.0, 9.0];
            for (index, height) in heights.into_iter().enumerate() {
                let place = (x + index as f32 * 4.1, y + 14.0 - height, 3.0, height);
                self.fill(place, 0.8, self.ink(Part::Load));
            }
        }
        if look.desktop_calendar {
            let (x, y) = card(Part::Calendar, 22.0);
            for index in 0..21 {
                let (column, row) = ((index % 7) as f32, (index / 7) as f32);
                let today = index == 9;
                let color = if today {
                    self.colors.text
                } else {
                    self.ink(Part::Calendar)
                };
                let place = (x + column * 4.7, y + 5.0 + row * 5.0, 2.6, 2.6);
                self.fill(place, 0.8, color);
            }
        }
    }
}

impl Part {
    /// How much closer the picture looks, and at which corner or side.
    fn view(self, look: &Appearance) -> (f32, Vec2) {
        match self {
            Self::Apps | Self::Row | Self::Hide => (1.0, Vec2::ZERO),
            Self::Height | Self::Names => (1.6, vec2(0.5, 1.0)),
            Self::Start | Self::Search | Self::Pins => {
                (1.9, vec2(if look.left { 0.0 } else { 0.5 }, 1.0))
            }
            Self::Date => (1.9, vec2(1.0, 1.0)),
            Self::Clock => (1.4, vec2(1.0, 0.0)),
            Self::Files | Self::Shortcuts => (1.4, vec2(0.0, 0.0)),
            Self::Load | Self::Storage | Self::Calendar => (1.4, vec2(1.0, 1.0)),
            #[cfg(any(target_os = "linux", windows))]
            Self::Corners => (1.0, Vec2::ZERO),
            #[cfg(not(windows))]
            Self::Dock => (1.0, Vec2::ZERO),
            #[cfg(target_os = "linux")]
            Self::Icons | Self::Peek | Self::Displays => (1.0, Vec2::ZERO),
        }
    }
}

/// Draws the desktop as it is with these options. It covers all of `place`, and
/// what lies outside has to be cut off by the painter.
pub fn paint(painter: &Painter, place: Rect, look: &Appearance, part: Part) {
    paint_with(wiz_ui::palette(painter.ctx()), painter, place, look, part);
}

/// The same in colors that are not used now.
pub fn paint_with(colors: Palette, painter: &Painter, place: Rect, look: &Appearance, part: Part) {
    paint_on(Ground::Theme, colors, painter, place, look, part);
}

/// What the drawing has behind the icons.
#[derive(Clone, Copy)]
pub enum Ground {
    /// Shades of the accent color.
    Theme,
    Shades(Color32),
    #[cfg(target_os = "linux")]
    Plain(Color32),
    #[cfg(target_os = "linux")]
    Picture(egui::TextureId),
}

pub fn paint_on(
    ground: Ground,
    colors: Palette,
    painter: &Painter,
    place: Rect,
    look: &Appearance,
    part: Part,
) {
    let (closer, side) = part.view(look);
    let size = (place.size() / SCREEN).max_elem() * closer * SCREEN;
    let place = Rect::from_min_size(place.min + (place.size() - size) * side, size);
    let pen = Pen {
        painter,
        place,
        colors,
        part,
    };
    pen.background(ground);
    #[cfg(not(windows))]
    if part == Part::Dock {
        return pen.dock(look);
    }
    #[cfg(target_os = "linux")]
    match part {
        Part::Icons => return pen.icons(look),
        Part::Peek => return pen.peek(look),
        Part::Displays => return pen.displays(look),
        _ => {}
    }
    // A close look at the bar, or what is open, has no room for the rest.
    if closer < 1.5 && part != Part::Apps {
        pen.widgets(look);
    }
    if gone(look, part) {
        pen.hidden_bar(look);
        return;
    }
    let first = pen.bar(look);
    #[cfg(any(target_os = "linux", windows))]
    if part == Part::Corners {
        pen.corners(look);
    }
    if part == Part::Apps {
        match look.launcher {
            Launcher::Start => pen.start(first, look),
            Launcher::Middle => pen.launcher(),
        }
    }
}

/// How many buttons the open apps have in the drawing, and how wide each is.
fn open_apps(look: &Appearance) -> (usize, f32) {
    let icon = (bar_height(look) * 0.5).round() - 0.5;
    match look.group_windows {
        Grouping::Always => (2, icon),
        Grouping::WhenFull => (3, 17.0),
        Grouping::Never => (3, 25.0),
    }
}

const PICTURE: Vec2 = vec2(80.0, 48.0);

/// A switch with a small picture of what it is about. The picture changes
/// together with it.
pub fn switch_row(
    ui: &mut Ui,
    label: &str,
    look: &mut Appearance,
    part: Part,
    option: fn(&mut Appearance) -> &mut bool,
) {
    ui.horizontal(|ui| {
        let (place, _) = ui.allocate_exact_size(PICTURE, egui::Sense::hover());
        let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(place));
        paint(&painter, place, look, part);
        let line = Stroke::new(1.0_f32, wiz_ui::palette(ui.ctx()).line);
        ui.painter()
            .rect_stroke(place, 4.0, line, StrokeKind::Outside);
        ui.add_space(4.0);
        ui.vertical(|ui| {
            ui.add_space((PICTURE.y - wiz_ui::CONTROL_HEIGHT) * 0.5);
            desktop::switch_row(ui, label, option(look));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::pos2;
    use wiz_ui::Product;

    /// The rectangles that are painted in the accent color, and all others.
    fn painted(look: Appearance, part: Part) -> (usize, usize) {
        let context = egui::Context::default();
        wiz_ui::configure_product_local(&context, Product::ShellWiz);
        let accent = wiz_ui::palette(&context).accent;
        let output = context.run_ui(egui::RawInput::default(), |ui| {
            let place = Rect::from_min_size(pos2(10.0, 10.0), vec2(160.0, 96.0));
            paint(ui.painter(), place, &look, part);
        });
        let mut found = (0, 0);
        for clipped in &output.shapes {
            if let egui::Shape::Rect(rect) = &clipped.shape {
                if rect.fill == accent || rect.stroke.color == accent {
                    found.0 += 1;
                } else {
                    found.1 += 1;
                }
            }
        }
        found
    }

    #[test]
    fn what_an_option_hides_is_not_in_its_picture() {
        let all = Appearance::default();
        for (part, change) in [
            (
                Part::Files,
                (|look| look.desktop_files = false) as fn(&mut Appearance),
            ),
            (Part::Shortcuts, |look| look.desktop_shortcuts = false),
            (Part::Load, |look| look.desktop_system = false),
            (Part::Storage, |look| look.storage = false),
            (Part::Pins, |look| look.show_pins = false),
            (Part::Date, |look| look.show_date = false),
            (Part::Search, |look| look.search = SearchStyle::Hidden),
        ] {
            let mut without = all;
            change(&mut without);
            assert!(painted(all, part).0 > 0, "{part:?}");
            assert_eq!(painted(without, part).0, 0, "{part:?}");
        }
        let calendar = Appearance {
            desktop_calendar: true,
            ..all
        };
        assert!(painted(calendar, Part::Calendar).0 > painted(all, Part::Calendar).0);
    }

    #[test]
    fn start_and_the_launcher_look_different() {
        let start = Appearance::default();
        let middle = Appearance {
            launcher: Launcher::Middle,
            start_button: false,
            ..start
        };
        assert_ne!(painted(start, Part::Apps), painted(middle, Part::Apps));
    }

    #[test]
    fn each_start_size_has_its_own_picture() {
        let sizes = [StartSize::Compact, StartSize::Normal, StartSize::Full];
        let [compact, normal, full] = sizes.map(|start_size| {
            let look = Appearance {
                start_size,
                ..Appearance::default()
            };
            let (accent, others) = painted(look, Part::Apps);
            accent + others
        });
        assert!(
            compact < normal && normal < full,
            "{compact} {normal} {full}"
        );
    }

    #[test]
    fn a_hidden_bar_takes_its_apps_out_of_the_desktop_pictures() {
        let shown = Appearance::default();
        let hidden = Appearance {
            hide_bar: HideBar::Always,
            ..shown
        };
        assert!(!gone(&shown, Part::Hide) && !gone(&hidden, Part::Pins));
        if !cfg!(windows) {
            assert!(gone(&hidden, Part::Hide));
            let (bar, edge) = (painted(shown, Part::Hide), painted(hidden, Part::Hide));
            assert!(edge.0 > 0 && edge.1 < bar.1, "{bar:?} {edge:?}");
        }
    }

    #[test]
    fn height_and_names_change_the_drawing() {
        let normal = Appearance::default();
        let large = Appearance {
            bar_size: BarSize::Large,
            ..normal
        };
        assert!(bar_height(&large) > bar_height(&normal));
        let named = Appearance {
            group_windows: Grouping::Never,
            ..normal
        };
        assert_eq!(painted(normal, Part::Names).0, 0);
        assert!(painted(named, Part::Names).0 > 0);
    }
}
