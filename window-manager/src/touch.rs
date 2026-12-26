//! Fingers on a touch screen: they reach the apps as touch, the headers of
//! windows as a pointer, and from an edge of the screen they ask the desktop
//! for something.

use std::time::{Duration, Instant};

use smithay::{
    backend::{
        input::{
            AbsolutePositionEvent, ButtonState, Event, InputBackend, InputEvent, MouseButton,
            TouchEvent, TouchSlot,
        },
        renderer::element::solid::SolidColorBuffer,
    },
    input::touch::{DownEvent, MotionEvent, UpEvent},
    utils::{Logical, Point, SERIAL_COUNTER},
};

use crate::{
    handlers::Focus,
    input::Under,
    layout::Area,
    messages::{News, Role, Side},
    state::State,
    windows::Mode,
};

/// A swipe starts this close to an edge.
const EDGE: f64 = 16.0;
/// Drawn this far in, it has arrived.
const FULL: f64 = 120.0;
/// A full-screen app keeps the edges until a second swipe within this time.
const AGAIN: Duration = Duration::from_secs(3);
/// A header that is held this long opens the menu of its window.
const LONG: Duration = Duration::from_millis(500);
/// A text field that speaks this soon after a touch was touched.
const SPOKE: Duration = Duration::from_millis(700);
const BTN_LEFT: u32 = 0x110;

/// The edge that a finger came down on.
fn edge_of(at: Point<f64, Logical>, screen: Area) -> Option<Side> {
    let (left, top) = (
        at.x - f64::from(screen.loc.x),
        at.y - f64::from(screen.loc.y),
    );
    let right = f64::from(screen.size.w) - left;
    let bottom = f64::from(screen.size.h) - top;
    [
        (left, Side::Left),
        (right, Side::Right),
        (bottom, Side::Bottom),
        (top, Side::Top),
    ]
    .into_iter()
    .filter(|(far, _)| (0.0..=EDGE).contains(far))
    .min_by(|one, other| one.0.total_cmp(&other.0))
    .map(|(_, side)| side)
}

/// How far in from its edge the finger is, 1 when it has arrived.
fn progress(side: Side, from: Point<f64, Logical>, now: Point<f64, Logical>) -> f64 {
    let way = match side {
        Side::Left => now.x - from.x,
        Side::Right => from.x - now.x,
        Side::Top => now.y - from.y,
        Side::Bottom => from.y - now.y,
    };
    (way / FULL).clamp(0.0, 1.0)
}

/// Let go past half the way it happens, before that it does not. A short flick
/// is enough as well.
fn lands(progress: f64, lasted: Duration) -> bool {
    progress >= 0.5 || (progress >= 0.2 && lasted < Duration::from_millis(200))
}

/// The mark that grows out of the edge with the finger.
pub struct Handle {
    monitor: usize,
    pub area: Area,
    pub color: SolidColorBuffer,
}

fn handle_area(side: Side, at: Point<f64, Logical>, screen: Area, progress: f64) -> Area {
    let deep = 4 + (progress * 28.0) as i32;
    let long = 160;
    let (x, y) = (at.x as i32, at.y as i32);
    let (left, top) = (screen.loc.x, screen.loc.y);
    let along = |middle: i32, start: i32, size: i32| {
        (middle - long / 2).clamp(start, (start + size - long).max(start))
    };
    match side {
        Side::Left => Area::new(
            (left, along(y, top, screen.size.h)).into(),
            (deep, long).into(),
        ),
        Side::Right => {
            let x = left + screen.size.w - deep;
            Area::new(
                (x, along(y, top, screen.size.h)).into(),
                (deep, long).into(),
            )
        }
        Side::Top => Area::new(
            (along(x, left, screen.size.w), top).into(),
            (long, deep).into(),
        ),
        Side::Bottom => {
            let y = top + screen.size.h - deep;
            Area::new(
                (along(x, left, screen.size.w), y).into(),
                (long, deep).into(),
            )
        }
    }
}

struct Swipe {
    slot: TouchSlot,
    side: Side,
    from: Point<f64, Logical>,
    at: Point<f64, Logical>,
    since: Instant,
    monitor: usize,
}

/// A finger that stands in for the pointer on a header of a window.
struct Held {
    slot: TouchSlot,
    window: u64,
    from: Point<f64, Logical>,
    since: Instant,
    moved: bool,
}

#[derive(Default)]
pub struct Fingers {
    swipe: Option<Swipe>,
    held: Option<Held>,
    handle: Option<Handle>,
    /// The edge of a full-screen app that was swiped once.
    armed: Option<(Side, Instant)>,
    touched: Option<Instant>,
}

impl Fingers {
    pub fn handle(&self, monitor: usize) -> Option<&Handle> {
        self.handle.as_ref().filter(|own| own.monitor == monitor)
    }

    pub fn just_touched(&self) -> bool {
        self.touched.is_some_and(|at| at.elapsed() < SPOKE)
    }

    /// Whether this swipe is the desktop's, when an app fills the screen.
    fn take(&mut self, side: Side, full: bool, now: Instant) -> bool {
        if !full {
            return true;
        }
        let again = self.armed.take();
        let second = again.is_some_and(|(own, at)| own == side && now - at < AGAIN);
        if !second {
            self.armed = Some((side, now));
        }
        second
    }
}

impl State {
    /// Returns whether this was a finger.
    pub fn touch<B: InputBackend>(&mut self, event: &InputEvent<B>) -> bool {
        match event {
            InputEvent::TouchDown { event } => {
                let at = self.finger(event);
                self.finger_down(event.slot(), at, Event::time_msec(event));
            }
            InputEvent::TouchMotion { event } => {
                let at = self.finger(event);
                self.finger_moved(event.slot(), at, Event::time_msec(event));
            }
            InputEvent::TouchUp { event } => {
                self.finger_up(event.slot(), Event::time_msec(event));
            }
            InputEvent::TouchFrame { .. } => {
                if let Some(touch) = self.seat.get_touch() {
                    touch.frame(self);
                }
            }
            InputEvent::TouchCancel { .. } => {
                (self.fingers.swipe, self.fingers.handle) = (None, None);
                self.fingers.held = None;
                if let Some(touch) = self.seat.get_touch() {
                    touch.cancel(self);
                }
                self.dirty = true;
            }
            _ => return false,
        }
        true
    }

    /// Where on the desktop. The screen of the computer is the one touched.
    fn finger<B: InputBackend>(
        &self,
        event: &impl AbsolutePositionEvent<B>,
    ) -> Point<f64, Logical> {
        let builtin = self.monitors.iter().position(|monitor| {
            let name = monitor.output.name();
            name.starts_with("eDP") || name.starts_with("LVDS")
        });
        let area = self.whole(builtin.or((!self.monitors.is_empty()).then_some(0)));
        event.position_transformed(area.size) + area.loc.to_f64()
    }

    fn finger_down(&mut self, slot: TouchSlot, at: Point<f64, Logical>, time: u32) {
        let now = Instant::now();
        self.fingers.touched = Some(now);
        let monitor = self.monitor_at(at);
        let side = monitor.and_then(|index| edge_of(at, self.monitors[index].area));
        if let (Some(monitor), Some(side)) = (monitor, side)
            && self.locked.is_none()
            && self.fingers.swipe.is_none()
        {
            let full = self.full_window(monitor).is_some();
            if self.fingers.take(side, full, now) {
                self.fingers.swipe = Some(Swipe {
                    slot,
                    side,
                    from: at,
                    at,
                    since: now,
                    monitor,
                });
                self.show_handle();
                return;
            }
        }
        match self.under(at) {
            Under::Header(window) => {
                let id = self.find(&window).map_or(0, |index| self.windows[index].id);
                self.fingers.held = Some(Held {
                    slot,
                    window: id,
                    from: at,
                    since: now,
                    moved: false,
                });
                self.press_as_pointer(at, ButtonState::Pressed, time);
            }
            Under::Edge(..) => {
                self.fingers.held = Some(Held {
                    slot,
                    window: 0,
                    from: at,
                    since: now,
                    moved: false,
                });
                self.press_as_pointer(at, ButtonState::Pressed, time);
            }
            Under::Surface(surface, corner, focus) => {
                self.touch_focus(focus);
                if let Some(touch) = self.seat.get_touch() {
                    let down = DownEvent {
                        slot,
                        location: at,
                        serial: SERIAL_COUNTER.next_serial(),
                        time,
                    };
                    touch.down(self, Some((surface, corner)), &down);
                }
            }
            Under::Nothing => self.set_focus(None),
        }
    }

    /// The keyboard goes where the finger is, as with a click.
    fn touch_focus(&mut self, focus: Option<Focus>) {
        match focus {
            Some(Focus::Window(window)) => {
                let index = self.find(&window);
                let role = index.map(|index| self.windows[index].role);
                if matches!(role, Some(Role::App | Role::Panel)) && !self.is_active(&window) {
                    self.activate(Some(window));
                }
            }
            Some(focus) => self.set_focus(Some(focus)),
            None => {}
        }
    }

    fn press_as_pointer(&mut self, at: Point<f64, Logical>, state: ButtonState, time: u32) {
        self.pointer_to(at, time);
        self.button_at(Some(MouseButton::Left), BTN_LEFT, state, time);
    }

    fn finger_moved(&mut self, slot: TouchSlot, at: Point<f64, Logical>, time: u32) {
        if let Some(swipe) = self.fingers.swipe.as_mut().filter(|own| own.slot == slot) {
            swipe.at = at;
            self.show_handle();
            return;
        }
        if let Some(held) = self.fingers.held.as_mut().filter(|own| own.slot == slot) {
            held.moved |= (at.x - held.from.x).abs().max((at.y - held.from.y).abs()) > 8.0;
            self.pointer_to(at, time);
            return;
        }
        let under = match self.under(at) {
            Under::Surface(surface, corner, _) => Some((surface, corner)),
            _ => None,
        };
        if let Some(touch) = self.seat.get_touch() {
            let motion = MotionEvent {
                slot,
                location: at,
                time,
            };
            touch.motion(self, under, &motion);
        }
    }

    fn finger_up(&mut self, slot: TouchSlot, time: u32) {
        self.fingers.touched = Some(Instant::now());
        if let Some(swipe) = self.fingers.swipe.take_if(|own| own.slot == slot) {
            self.fingers.handle = None;
            self.dirty = true;
            if lands(
                progress(swipe.side, swipe.from, swipe.at),
                swipe.since.elapsed(),
            ) {
                self.arrived(swipe.side, swipe.monitor, swipe.at);
            }
            return;
        }
        if let Some(held) = self.fingers.held.take_if(|own| own.slot == slot) {
            self.press_as_pointer(self.pointer, ButtonState::Released, time);
            let index = self
                .windows
                .iter()
                .position(|other| other.id == held.window);
            if let Some(index) = index.filter(|_| !held.moved && held.since.elapsed() >= LONG) {
                self.tell_menu(index, false);
            }
            return;
        }
        if let Some(touch) = self.seat.get_touch() {
            let serial = SERIAL_COUNTER.next_serial();
            touch.up(self, &UpEvent { slot, serial, time });
        }
    }

    fn show_handle(&mut self) {
        let Some(swipe) = &self.fingers.swipe else {
            return;
        };
        let progress = progress(swipe.side, swipe.from, swipe.at);
        let screen = self.monitors[swipe.monitor].area;
        let area = handle_area(swipe.side, swipe.at, screen, progress);
        // Past half the way it is clear that letting go does something.
        let color = if progress >= 0.5 {
            [0.40, 0.62, 0.95, 0.95]
        } else {
            [0.55, 0.55, 0.55, 0.75]
        };
        self.fingers.handle = Some(Handle {
            monitor: swipe.monitor,
            area,
            color: SolidColorBuffer::new(area.size, color),
        });
        self.dirty = true;
    }

    /// The top edge belongs to the window there, the others to the desktop.
    fn arrived(&mut self, side: Side, monitor: usize, at: Point<f64, Logical>) {
        if side != Side::Top {
            self.tell_shell(&News::Edge { from: side });
            return;
        }
        if let Some(index) = self.full_window(monitor) {
            self.show_as(index, Mode::Maximized);
        } else if let Some(Focus::Window(window)) = &self.focus
            && let Some(index) = self.find(window)
            && self.windows[index].mode == Mode::Maximized
        {
            self.pointer = at;
            self.tell_menu(index, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Area {
        Area::new((100, 0).into(), (1000, 600).into())
    }

    #[test]
    fn only_a_finger_at_an_edge_starts_a_swipe() {
        let of = |x: f64, y: f64| edge_of((x, y).into(), screen());
        assert_eq!(of(105.0, 300.0), Some(Side::Left));
        assert_eq!(of(1095.0, 300.0), Some(Side::Right));
        assert_eq!(of(600.0, 590.0), Some(Side::Bottom));
        assert_eq!(of(600.0, 3.0), Some(Side::Top));
        // In a corner the nearer edge has it.
        assert_eq!(of(110.0, 598.0), Some(Side::Bottom));
        assert_eq!(of(600.0, 300.0), None);
        assert_eq!(of(50.0, 300.0), None);
    }

    #[test]
    fn a_swipe_is_let_go_halfway_or_flicked() {
        let from: Point<f64, Logical> = (100.0, 300.0).into();
        assert_eq!(progress(Side::Left, from, (160.0, 310.0).into()), 0.5);
        assert_eq!(progress(Side::Left, from, (90.0, 300.0).into()), 0.0);
        assert_eq!(progress(Side::Bottom, from, (100.0, 0.0).into()), 1.0);
        let slow = Duration::from_secs(1);
        assert!(lands(0.5, slow));
        assert!(!lands(0.45, slow));
        assert!(lands(0.25, Duration::from_millis(120)));
        assert!(!lands(0.1, Duration::from_millis(120)));
    }

    #[test]
    fn a_full_screen_app_keeps_the_edges_until_a_second_swipe() {
        let mut fingers = Fingers::default();
        let now = Instant::now();
        assert!(fingers.take(Side::Left, false, now));
        assert!(!fingers.take(Side::Left, true, now));
        assert!(fingers.take(Side::Left, true, now + Duration::from_secs(1)));
        // The next one starts over, and so does one after a long while.
        assert!(!fingers.take(Side::Left, true, now + Duration::from_secs(2)));
        assert!(!fingers.take(Side::Left, true, now + Duration::from_secs(20)));
        assert!(!fingers.take(Side::Right, true, now + Duration::from_secs(20)));
    }

    #[test]
    fn the_mark_grows_with_the_finger_and_stays_on_the_screen() {
        let small = handle_area(Side::Left, (100.0, 590.0).into(), screen(), 0.0);
        let large = handle_area(Side::Left, (100.0, 590.0).into(), screen(), 1.0);
        assert!(large.size.w > small.size.w);
        assert!(screen().contains_rect(large));
        let right = handle_area(Side::Right, (1100.0, 0.0).into(), screen(), 0.5);
        assert!(screen().contains_rect(right));
    }
}
