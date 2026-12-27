//! The edge of the screen that the taskbar is on, and all the places that
//! follow from it. "Along" runs beside the edge, "across" away from it.
//! Everything that draws or places something for the bar asks here.
use crate::model::{Appearance, BarPosition, BarShape, BarSize};
use eframe::egui::{Align, Pos2, Rect, RectAlign, Response, Tooltip, Vec2, pos2, vec2};

/// From the screen edge to a floating bar.
pub const GAP: f32 = 8.0;
/// The corners of a floating bar.
pub const ROUNDING: f32 = 14.0;
/// A column is this much wider than a row is high, to hold a clock.
const WIDER: f32 = 8.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dock {
    pub edge: BarPosition,
    pub floating: bool,
    pub size: BarSize,
}

impl Dock {
    pub fn of(look: &Appearance) -> Self {
        // Windows keeps its bar at the bottom in its own way.
        if cfg!(windows) {
            return Self {
                size: look.bar_size,
                ..Self::default()
            };
        }
        Self {
            edge: look.bar_position,
            floating: look.bar_shape == BarShape::Floating,
            size: look.bar_size,
        }
    }

    pub fn vertical(self) -> bool {
        matches!(self.edge, BarPosition::Left | BarPosition::Right)
    }

    /// How thick the bar itself is.
    pub fn thickness(self) -> f32 {
        let height = self.size.measures().height;
        if self.vertical() {
            height + WIDER
        } else {
            height
        }
    }

    pub fn gap(self) -> f32 {
        if self.floating { GAP } else { 0.0 }
    }

    /// The room from the screen edge that is the bar's.
    pub fn depth(self) -> f32 {
        self.thickness() + self.gap()
    }

    /// One step toward the screen edge.
    pub fn out(self) -> Vec2 {
        match self.edge {
            BarPosition::Bottom => vec2(0.0, 1.0),
            BarPosition::Top => vec2(0.0, -1.0),
            BarPosition::Left => vec2(-1.0, 0.0),
            BarPosition::Right => vec2(1.0, 0.0),
        }
    }

    /// A way along the bar.
    pub fn way(self, distance: f32) -> Vec2 {
        if self.vertical() {
            vec2(0.0, distance)
        } else {
            vec2(distance, 0.0)
        }
    }

    pub fn along(self, point: Pos2) -> f32 {
        if self.vertical() { point.y } else { point.x }
    }

    pub fn start(self, rect: Rect) -> f32 {
        self.along(rect.min)
    }

    pub fn end(self, rect: Rect) -> f32 {
        self.along(rect.max)
    }

    pub fn length(self, rect: Rect) -> f32 {
        self.end(rect) - self.start(rect)
    }

    fn breadth(self, rect: Rect) -> f32 {
        if self.vertical() {
            rect.width()
        } else {
            rect.height()
        }
    }

    /// The part of `surface` from `start` along it, `length` long and `breadth`
    /// across. It is in the middle across, moved by `aside` away from the
    /// left or the top.
    pub fn part(self, surface: Rect, start: f32, length: f32, aside: f32, breadth: f32) -> Rect {
        let middle = surface.center();
        if self.vertical() {
            let left = middle.x + aside - breadth * 0.5;
            Rect::from_min_size(pos2(left, start), vec2(breadth, length))
        } else {
            let top = middle.y + aside - breadth * 0.5;
            Rect::from_min_size(pos2(start, top), vec2(length, breadth))
        }
    }

    /// The strip of `screen` at the edge that is `breadth` wide.
    pub fn band(self, screen: Rect, breadth: f32) -> Rect {
        let mut band = screen;
        match self.edge {
            BarPosition::Bottom => band.min.y = (screen.max.y - breadth).max(screen.min.y),
            BarPosition::Top => band.max.y = (screen.min.y + breadth).min(screen.max.y),
            BarPosition::Left => band.max.x = (screen.min.x + breadth).min(screen.max.x),
            BarPosition::Right => band.min.x = (screen.max.x - breadth).max(screen.min.x),
        }
        band
    }

    /// The rectangle of the bar on `screen`. `content` is how long a floating
    /// one has to be, and the others fill the edge.
    pub fn bar(self, screen: Rect, content: f32) -> Rect {
        let band = self.band(screen, self.depth());
        if !self.floating {
            return band;
        }
        let whole = self.length(band);
        let length = content.min(whole - 2.0 * GAP).max(0.0);
        let start = (self.start(band) + (whole - length) * 0.5).round();
        let aside = -self.gap() * 0.5;
        let aside = aside * (self.out().x + self.out().y);
        self.part(band, start, length, aside, self.breadth(band) - self.gap())
    }

    /// Where on `bounds` things may open: the inner side of the bar, `gap`
    /// away from it.
    pub fn room(self, bounds: Rect, bar: Rect, gap: f32) -> Rect {
        let mut room = bounds;
        match self.edge {
            BarPosition::Bottom => {
                room.max.y = (bar.top() - gap).clamp(bounds.top(), bounds.bottom())
            }
            BarPosition::Top => {
                room.min.y = (bar.bottom() + gap).clamp(bounds.top(), bounds.bottom())
            }
            BarPosition::Left => {
                room.min.x = (bar.right() + gap).clamp(bounds.left(), bounds.right())
            }
            BarPosition::Right => {
                room.max.x = (bar.left() - gap).clamp(bounds.left(), bounds.right())
            }
        }
        room
    }

    /// The largest panel: a margin of 24 points at the ends, and 10 at the
    /// far side.
    pub fn most(self, bounds: Rect, room: Rect) -> Vec2 {
        let (along, across) = (self.length(bounds) - 24.0, self.breadth(room) - 10.0);
        if self.vertical() {
            vec2(across, along)
        } else {
            vec2(along, across)
        }
    }

    /// A panel of at most `size` at one end of the bar or in its middle, `10`
    /// points away from it.
    pub fn panel(self, bounds: Rect, bar: Rect, size: Vec2, align: Align) -> Rect {
        let room = self.room(bounds, bar, 10.0);
        let size = size.min(self.most(bounds, room));
        let length = if self.vertical() { size.y } else { size.x };
        // A floating bar has its panels beside itself, not at the screen ends.
        let span = if self.floating { bar } else { bounds };
        let start = match align {
            Align::Min => self.start(span) + 12.0,
            Align::Center => (self.along(span.center()) - length * 0.5).round(),
            Align::Max => self.end(span) - length - 12.0,
        };
        let least = self.start(bounds) + 12.0;
        let most = (self.end(bounds) - 12.0 - length).max(least);
        self.beside(room, size, start.clamp(least, most))
    }

    /// The line that divides the bar from the rest of the screen.
    pub fn inner_edge(self, bar: Rect) -> [Pos2; 2] {
        let bar = bar.shrink(0.5);
        let outer = bar.expand(0.5);
        let across = |x: f32| [pos2(x, outer.top()), pos2(x, outer.bottom())];
        let level = |y: f32| [pos2(outer.left(), y), pos2(outer.right(), y)];
        match self.edge {
            BarPosition::Bottom => level(bar.top()),
            BarPosition::Top => level(bar.bottom()),
            BarPosition::Left => across(bar.right()),
            BarPosition::Right => across(bar.left()),
        }
    }

    /// Something of `size` in `room`, on the side of the bar, with its middle
    /// at `anchor` along the bar as far as `margin` from the ends allows.
    pub fn against(self, room: Rect, size: Vec2, anchor: f32, margin: f32) -> Rect {
        let length = if self.vertical() { size.y } else { size.x };
        let least = self.start(room) + margin;
        let most = (self.end(room) - margin - length).max(least);
        self.beside(room, size, (anchor - length * 0.5).clamp(least, most))
    }

    /// Something of `size` on the side of the bar, from `start` along it.
    pub fn beside(self, room: Rect, size: Vec2, start: f32) -> Rect {
        let min = match self.edge {
            BarPosition::Bottom => pos2(start, room.bottom() - size.y),
            BarPosition::Top => pos2(start, room.top()),
            BarPosition::Left => pos2(room.left(), start),
            BarPosition::Right => pos2(room.right() - size.x, start),
        };
        Rect::from_min_size(min, size)
    }

    /// Makes `popup` `height` high without letting go of the side it hangs on.
    /// A column has its panels at the lower end.
    pub fn grow(self, popup: Rect, height: f32) -> Rect {
        let mut popup = popup;
        if self.edge == BarPosition::Top {
            popup.max.y = popup.min.y + height;
        } else {
            popup.min.y = popup.max.y - height;
        }
        popup
    }

    /// How far inside `screen` a point is, from the edge of the bar.
    pub fn inward(self, screen: Rect, point: Pos2) -> f32 {
        match self.edge {
            BarPosition::Bottom => screen.bottom() - point.y,
            BarPosition::Top => point.y - screen.top(),
            BarPosition::Left => point.x - screen.left(),
            BarPosition::Right => screen.right() - point.x,
        }
    }

    /// The bar with the gap between it and its screen edge.
    #[cfg(any(target_os = "linux", test))]
    pub fn to_edge(self, bar: Rect) -> Rect {
        bar.union(bar.translate(self.out() * self.gap()))
    }

    /// How far a point is from the bar, on its inner side.
    pub fn beyond(self, bar: Rect, point: Pos2) -> f32 {
        match self.edge {
            BarPosition::Bottom => bar.top() - point.y,
            BarPosition::Top => point.y - bar.bottom(),
            BarPosition::Left => point.x - bar.right(),
            BarPosition::Right => bar.left() - point.x,
        }
    }

    /// A line in `rect` on the side of the screen edge, `inset` from it and
    /// `width` thick. It runs `length` along, around `middle`.
    pub fn line(self, rect: Rect, middle: f32, length: f32, inset: f32, width: f32) -> Rect {
        let start = middle - length * 0.5;
        match self.edge {
            BarPosition::Bottom => {
                let top = rect.bottom() - inset - width;
                Rect::from_min_size(pos2(start, top), vec2(length, width))
            }
            BarPosition::Top => {
                Rect::from_min_size(pos2(start, rect.top() + inset), vec2(length, width))
            }
            BarPosition::Left => {
                Rect::from_min_size(pos2(rect.left() + inset, start), vec2(width, length))
            }
            BarPosition::Right => {
                let left = rect.right() - inset - width;
                Rect::from_min_size(pos2(left, start), vec2(width, length))
            }
        }
    }

    /// Shows a name bubble on the inner side of the bar.
    pub fn tip(self, response: Response, text: impl Into<String>) -> Response {
        let align = match self.edge {
            // Where there is room it goes as it always did.
            BarPosition::Bottom | BarPosition::Top => return response.on_hover_text(text.into()),
            BarPosition::Left => RectAlign::RIGHT,
            BarPosition::Right => RectAlign::LEFT,
        };
        let text = text.into();
        let mut tooltip = Tooltip::for_enabled(&response);
        tooltip.popup = tooltip.popup.align(align);
        tooltip.show(|ui| {
            ui.label(text);
        });
        response
    }

    /// The window of the bar and its panels on `screen`: left, top, right,
    /// bottom in pixels, `breadth` from the edge.
    #[cfg(any(target_os = "linux", test))]
    pub fn window(self, screen: [i32; 4], breadth: i32) -> [i32; 4] {
        let [left, top, right, bottom] = screen;
        match self.edge {
            BarPosition::Bottom => [left, bottom - breadth.min(bottom - top), right, bottom],
            BarPosition::Top => [left, top, right, top + breadth.min(bottom - top)],
            BarPosition::Left => [left, top, left + breadth.min(right - left), bottom],
            BarPosition::Right => [right - breadth.min(right - left), top, right, bottom],
        }
    }

    /// The twelve numbers that keep `depth` pixels of `screen` free. They are
    /// measured from the edges of all screens together.
    #[cfg(any(target_os = "linux", test))]
    pub fn strut(self, screen: [i32; 4], whole: [i32; 4], depth: i32) -> [u32; 12] {
        let [left, top, right, bottom] = screen;
        let count = |value: i32| value.max(0) as u32;
        let (side, amount, first, last) = match self.edge {
            BarPosition::Left => (0, left - whole[0] + depth, top, bottom),
            BarPosition::Right => (1, whole[2] - right + depth, top, bottom),
            BarPosition::Top => (2, top - whole[1] + depth, left, right),
            BarPosition::Bottom => (3, whole[3] - bottom + depth, left, right),
        };
        let mut strut = [0; 12];
        strut[side] = count(amount);
        strut[4 + side * 2] = count(first);
        strut[5 + side * 2] = count(last - 1);
        strut
    }
}

// Tests run side by side, and each one has its own bar.
#[cfg(test)]
thread_local! {
    static NOW: std::cell::Cell<Dock> = std::cell::Cell::new(Dock::default());
}
#[cfg(not(test))]
static NOW: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The bar is drawn from the options, but its window and the room it keeps free
/// only need to know this. It is remembered each frame.
pub fn choose(dock: Dock) {
    crate::bar_size::choose(dock.size);
    #[cfg(test)]
    NOW.set(dock);
    #[cfg(not(test))]
    {
        let code = dock.edge as u8 | u8::from(dock.floating) << 2;
        NOW.store(code, std::sync::atomic::Ordering::Relaxed);
    }
}

pub fn chosen() -> Dock {
    #[cfg(test)]
    return NOW.get();
    #[cfg(not(test))]
    {
        let code = NOW.load(std::sync::atomic::Ordering::Relaxed);
        Dock {
            edge: BarPosition::from_number(usize::from(code & 3)),
            floating: code & 4 != 0,
            size: crate::bar_size::chosen(),
        }
    }
}

#[cfg(test)]
#[path = "bar_edge/tests.rs"]
mod tests;
