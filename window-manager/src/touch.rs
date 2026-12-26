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
    swipe::{self, AGAIN, Verdict},
    windows::Mode,
};

/// A header that is held this long opens the menu of its window.
const LONG: Duration = Duration::from_millis(500);
/// A text field that speaks this soon after a touch was touched.
const SPOKE: Duration = Duration::from_millis(700);
const BTN_LEFT: u32 = 0x110;

/// The mark that grows out of the edge with the finger.
pub struct Handle {
    monitor: usize,
    pub area: Area,
    pub color: SolidColorBuffer,
}

/// Where a finger at an edge came from.
#[derive(Clone, Copy)]
struct Start {
    side: Side,
    from: Point<f64, Logical>,
    at: Point<f64, Logical>,
    since: Instant,
    monitor: usize,
}

impl Start {
    fn lands(self) -> bool {
        let progress = swipe::progress(self.side, self.from, self.at);
        swipe::lands(progress, self.since.elapsed())
    }
}

#[derive(Clone, Copy)]
enum Finger {
    /// An app has it. At an edge of a full-screen app it is remembered.
    App(Option<Start>),
    /// It stands in for the pointer on a header of a window.
    Header {
        window: u64,
        from: Point<f64, Logical>,
        since: Instant,
        moved: bool,
    },
    /// At an edge, and nobody has it yet.
    Waiting(Start),
    /// Drawn in from an edge.
    Swipe(Start),
    /// It means nothing.
    Ignored,
}

#[derive(Default)]
pub struct Fingers {
    down: Vec<(TouchSlot, Finger)>,
    /// Which edges do something, by `swipe::number`.
    pub on: [bool; 4],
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

    /// Whether this is the second swipe at this edge, which is the desktop's.
    fn second(&mut self, side: Side, now: Instant) -> bool {
        let again = self
            .armed
            .is_some_and(|(own, at)| own == side && now - at < AGAIN);
        if again {
            self.armed = None;
        }
        again
    }

    fn take(&mut self, slot: TouchSlot) -> Option<Finger> {
        let index = self.down.iter().position(|(own, _)| *own == slot)?;
        Some(self.down.remove(index).1)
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
            InputEvent::TouchFrame { .. } => self.touch_frame(),
            InputEvent::TouchCancel { .. } => self.drop_fingers(),
            _ => return false,
        }
        true
    }

    fn touch_frame(&mut self) {
        if let Some(touch) = self.seat.get_touch() {
            touch.frame(self);
        }
    }

    /// Lets every finger go without anything happening.
    fn drop_fingers(&mut self) {
        let down = std::mem::take(&mut self.fingers.down);
        self.fingers.handle = None;
        self.fingers.armed = None;
        if down
            .iter()
            .any(|(_, finger)| matches!(finger, Finger::Header { .. }))
        {
            let time = 0;
            self.button_at(
                Some(MouseButton::Left),
                BTN_LEFT,
                ButtonState::Released,
                time,
            );
        }
        if let Some(touch) = self.seat.get_touch() {
            touch.cancel(self);
        }
        self.dirty = true;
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

    /// The uppermost window of this screen, when it is maximized or fills it.
    fn large_window(&self, monitor: usize) -> Option<usize> {
        let top = self.windows.iter().rposition(|managed| {
            let app = managed.role == Role::App && managed.visible();
            app && self.monitor_of(managed.area) == Some(monitor)
        })?;
        (self.windows[top].mode != Mode::Normal).then_some(top)
    }

    fn finger_down(&mut self, slot: TouchSlot, at: Point<f64, Logical>, time: u32) {
        // Nothing on the lock screen is for a finger.
        if self.locked.is_some() {
            if !self.fingers.down.is_empty() {
                self.drop_fingers();
            }
            return;
        }
        // Two fingers belong to the app, also when one of them is at an edge.
        self.give_back_all(time);
        let now = Instant::now();
        let monitor = self.monitor_at(at);
        let side = monitor.and_then(|index| swipe::edge_of(at, self.monitors[index].area));
        let edge = match (monitor, side) {
            (Some(monitor), Some(side))
                if self.fingers.on[swipe::number(side)]
                    && self.fingers.down.is_empty()
                    && (side != Side::Top || self.large_window(monitor).is_some()) =>
            {
                Some(Start {
                    side,
                    from: at,
                    at,
                    since: now,
                    monitor,
                })
            }
            _ => None,
        };
        let finger = match edge {
            Some(start)
                if self.full_window(start.monitor).is_none()
                    || self.fingers.second(start.side, now) =>
            {
                Finger::Waiting(start)
            }
            // A full-screen app has the first swipe.
            full => match self.deliver(slot, at, time) {
                Finger::App(_) => Finger::App(full),
                other => other,
            },
        };
        self.fingers.down.push((slot, finger));
    }

    /// Hands a new finger to what is under it.
    fn deliver(&mut self, slot: TouchSlot, at: Point<f64, Logical>, time: u32) -> Finger {
        let header = |window| Finger::Header {
            window,
            from: at,
            since: Instant::now(),
            moved: false,
        };
        // There is only one pointer to stand in for.
        let busy = self
            .fingers
            .down
            .iter()
            .any(|(_, finger)| matches!(finger, Finger::Header { .. }));
        match self.under(at) {
            Under::Header(window) if !busy => {
                let id = self.find(&window).map_or(0, |index| self.windows[index].id);
                self.press_as_pointer(at, time);
                header(id)
            }
            Under::Edge(..) if !busy => {
                self.press_as_pointer(at, time);
                header(0)
            }
            Under::Header(_) | Under::Edge(..) => Finger::Ignored,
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
                Finger::App(None)
            }
            Under::Nothing => {
                self.set_focus(None);
                Finger::Ignored
            }
        }
    }

    /// The keyboard goes where the finger is, as with a click. A field that
    /// speaks next was touched, unless the finger is on our keys.
    fn touch_focus(&mut self, focus: Option<Focus>) {
        let mut keys = false;
        match focus {
            Some(Focus::Window(window)) => {
                let index = self.find(&window);
                if let Some(index) = index {
                    self.ask_alive(index);
                }
                let role = index.map(|index| self.windows[index].role);
                keys = role == Some(Role::Keys);
                let ready = index.is_none_or(|index| self.in_front(index));
                if matches!(role, Some(Role::App | Role::Panel))
                    && !(ready && self.is_active(&window))
                {
                    self.activate(Some(window));
                }
            }
            Some(focus) => self.set_focus(Some(focus)),
            None => {}
        }
        if !keys {
            self.fingers.touched = Some(Instant::now());
        }
    }

    fn press_as_pointer(&mut self, at: Point<f64, Logical>, time: u32) {
        self.pointer_to(at, time);
        self.button_at(
            Some(MouseButton::Left),
            BTN_LEFT,
            ButtonState::Pressed,
            time,
        );
    }

    /// The fingers that nobody has yet go to what was under them.
    fn give_back_all(&mut self, time: u32) {
        for index in 0..self.fingers.down.len() {
            let (slot, finger) = self.fingers.down[index];
            if let Finger::Waiting(start) = finger {
                self.fingers.down[index].1 = self.deliver(slot, start.from, time);
                self.touch_frame();
            }
        }
    }

    fn finger_moved(&mut self, slot: TouchSlot, at: Point<f64, Logical>, time: u32) {
        if self.locked.is_some() {
            if !self.fingers.down.is_empty() {
                self.drop_fingers();
            }
            return;
        }
        let Some(finger) = self.fingers.take(slot) else {
            return;
        };
        let finger = match finger {
            Finger::Waiting(mut start) => {
                start.at = at;
                match swipe::decide(start.side, start.from, at) {
                    Verdict::Wait => Finger::Waiting(start),
                    Verdict::Swipe => {
                        self.show_handle(start);
                        Finger::Swipe(start)
                    }
                    Verdict::GiveBack => {
                        let given = self.deliver(slot, start.from, time);
                        self.touch_frame();
                        self.move_finger(slot, given, at, time)
                    }
                }
            }
            Finger::Swipe(mut start) => {
                start.at = at;
                self.show_handle(start);
                Finger::Swipe(start)
            }
            other => self.move_finger(slot, other, at, time),
        };
        self.fingers.down.push((slot, finger));
    }

    /// Moves a finger that somebody has.
    fn move_finger(
        &mut self,
        slot: TouchSlot,
        finger: Finger,
        at: Point<f64, Logical>,
        time: u32,
    ) -> Finger {
        match finger {
            Finger::Header {
                window,
                from,
                since,
                moved,
            } => {
                let far = (at.x - from.x).abs().max((at.y - from.y).abs()) > 8.0;
                self.pointer_to(at, time);
                Finger::Header {
                    window,
                    from,
                    since,
                    moved: moved || far,
                }
            }
            Finger::App(edge) => {
                if let Some(touch) = self.seat.get_touch() {
                    let motion = MotionEvent {
                        slot,
                        location: at,
                        time,
                    };
                    touch.motion(self, None, &motion);
                }
                Finger::App(edge.map(|start| Start { at, ..start }))
            }
            other => other,
        }
    }

    fn finger_up(&mut self, slot: TouchSlot, time: u32) {
        if self.locked.is_some() {
            if !self.fingers.down.is_empty() {
                self.drop_fingers();
            }
            return;
        }
        let Some(finger) = self.fingers.take(slot) else {
            return;
        };
        match finger {
            Finger::Swipe(start) => {
                self.fingers.handle = None;
                self.dirty = true;
                if start.lands() {
                    self.arrived(start);
                }
            }
            // A tap close to the edge is a tap like all others.
            Finger::Waiting(start) => {
                let given = self.deliver(slot, start.from, time);
                self.touch_frame();
                self.lift(slot, given, time);
            }
            other => self.lift(slot, other, time),
        }
    }

    fn lift(&mut self, slot: TouchSlot, finger: Finger, time: u32) {
        match finger {
            Finger::Header {
                window,
                since,
                moved,
                ..
            } => {
                self.button_at(
                    Some(MouseButton::Left),
                    BTN_LEFT,
                    ButtonState::Released,
                    time,
                );
                let index = self.windows.iter().position(|other| other.id == window);
                if let Some(index) = index.filter(|_| !moved && since.elapsed() >= LONG) {
                    self.tell_menu(index, false);
                }
            }
            Finger::App(edge) => {
                if let Some(touch) = self.seat.get_touch() {
                    let serial = SERIAL_COUNTER.next_serial();
                    touch.up(self, &UpEvent { slot, serial, time });
                }
                if let Some(start) = edge.filter(|start| start.lands()) {
                    self.fingers.armed = Some((start.side, Instant::now()));
                }
            }
            _ => {}
        }
    }

    fn show_handle(&mut self, start: Start) {
        let progress = swipe::progress(start.side, start.from, start.at);
        let screen = self.monitors[start.monitor].area;
        let area = swipe::handle_area(start.side, start.at, screen, progress);
        // Past half the way it is clear that letting go does something.
        let color = self
            .windows
            .first()
            .filter(|_| progress >= 0.5)
            .map_or([0.55, 0.55, 0.55, 0.75], |managed| {
                managed.frame.accent(0.95)
            });
        self.fingers.handle = Some(Handle {
            monitor: start.monitor,
            area,
            color: SolidColorBuffer::new(area.size, color),
        });
        self.dirty = true;
    }

    /// The top edge belongs to the window there, the others to the desktop.
    fn arrived(&mut self, start: Start) {
        if start.side == Side::Top {
            if let Some(index) = self.full_window(start.monitor) {
                self.show_as(index, Mode::Maximized);
            } else if let Some(index) = self.large_window(start.monitor) {
                self.pointer = start.at;
                self.tell_menu(index, false);
            }
            return;
        }
        let screen = self.monitors[start.monitor].area;
        let low = start.from.y > f64::from(screen.loc.y) + f64::from(screen.size.h) / 2.0;
        self.tell_shell(&News::Edge {
            from: start.side,
            low,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_screen_app_keeps_an_edge_until_a_second_swipe() {
        let mut fingers = Fingers::default();
        let now = Instant::now();
        assert!(!fingers.second(Side::Left, now));
        fingers.armed = Some((Side::Left, now));
        assert!(!fingers.second(Side::Right, now));
        assert!(fingers.second(Side::Left, now + Duration::from_secs(1)));
        // It starts over, and so it does after a long while.
        assert!(!fingers.second(Side::Left, now + Duration::from_secs(2)));
        fingers.armed = Some((Side::Left, now));
        assert!(!fingers.second(Side::Left, now + Duration::from_secs(20)));
    }
}
