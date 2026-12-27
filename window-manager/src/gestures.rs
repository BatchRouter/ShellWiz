//! Fingers on a touchpad. Three or four of them go from one workspace to the
//! next, and the windows follow them, or they start what somebody chose for
//! them. Everything else belongs to the app.

use std::time::Instant;

use smithay::{
    backend::input::{
        Event, GestureBeginEvent as _, GestureEndEvent as _, GesturePinchUpdateEvent as _,
        GestureSwipeUpdateEvent as _, InputBackend, InputEvent,
    },
    input::pointer::{
        GestureHoldBeginEvent, GestureHoldEndEvent, GesturePinchBeginEvent, GesturePinchEndEvent,
        GesturePinchUpdateEvent, GestureSwipeBeginEvent, GestureSwipeEndEvent,
        GestureSwipeUpdateEvent,
    },
    utils::{Logical, Point, SERIAL_COUNTER},
};

use crate::{
    messages::{News, SWIPES},
    motion::Motion,
    state::State,
};

/// So far the fingers go from one workspace to the next.
const WHOLE: f64 = 400.0;
/// Before that it is not clear which way they go.
const CLEAR: f64 = 12.0;
/// Fingers that are faster than this, in a millisecond, need no long way.
const FAST: f64 = 0.45;
/// So far the fingers go before they start something.
const ENOUGH: f64 = 80.0;
/// So much of the next workspace can be seen where there is none.
const SPRING: f64 = 0.12;

/// What swipes are for.
#[derive(Clone, Copy, Debug)]
pub struct Swipes {
    /// Sideways they change the workspace.
    pub workspaces: bool,
    /// Those that start something, in the order of `Ask::Swipes`.
    pub on: [bool; SWIPES],
}

impl Default for Swipes {
    fn default() -> Self {
        Self {
            workspaces: true,
            on: [false; SWIPES],
        }
    }
}

impl Swipes {
    /// Whether so many fingers belong to us and not to the app.
    fn take(&self, fingers: u32) -> bool {
        match fingers {
            3 => self.workspaces || self.on[..2].contains(&true),
            4 => self.workspaces || self.on[2..].contains(&true),
            _ => false,
        }
    }

    /// Whether the windows follow so many fingers to a side.
    fn slide(&self, fingers: u32) -> bool {
        self.workspaces && !(fingers == 4 && self.on[4..].contains(&true))
    }
}

/// Fingers that are on their way.
#[derive(Clone, Copy, Debug, Default)]
pub struct Swipe {
    fingers: u32,
    /// They have started something, and the rest of the way means nothing.
    done: bool,
    went: Point<f64, Logical>,
    /// Whether they go to a side. `None` until that is clear.
    across: Option<bool>,
    speed: f64,
    last: u32,
}

impl Swipe {
    fn new(fingers: u32, time: u32) -> Self {
        Self {
            fingers,
            last: time,
            ..Self::default()
        }
    }

    fn go(&mut self, by: Point<f64, Logical>, time: u32) {
        self.went += by;
        let passed = f64::from(time.wrapping_sub(self.last).clamp(1, 1000));
        // The last 40 milliseconds or so decide.
        let part = (passed / 40.0).min(1.0);
        self.speed += (by.x / passed - self.speed) * part;
        self.last = time;
        if self.across.is_none() && self.went.x.hypot(self.went.y) > CLEAR {
            self.across = Some(self.went.x.abs() > self.went.y.abs());
        }
    }

    /// Which of `Swipes::on` these fingers mean by now.
    fn way(&self) -> Option<usize> {
        let far = |went: f64| went.abs() > ENOUGH;
        match (self.across?, self.fingers) {
            (false, 3) if far(self.went.y) => Some(usize::from(self.went.y > 0.0)),
            (false, 4) if far(self.went.y) => Some(2 + usize::from(self.went.y > 0.0)),
            (true, 4) if far(self.went.x) => Some(4 + usize::from(self.went.x > 0.0)),
            _ => None,
        }
    }

    /// How far the windows are, in workspaces to the right. `before` and
    /// `after` say whether there is another workspace on that side.
    fn part(&self, before: bool, after: bool) -> f64 {
        if self.across != Some(true) {
            return 0.0;
        }
        let part = self.went.x / WHOLE;
        let free = if part > 0.0 { before } else { after };
        if free {
            part.clamp(-1.0, 1.0)
        } else {
            // It gives a little, and less and less.
            part.signum() * SPRING * (1.0 - (-part.abs() * 2.0).exp())
        }
    }

    /// The speed when the fingers let go. Whoever rests before that is not
    /// fast any more.
    fn lets_go(&self, time: u32) -> f64 {
        let rested = time.wrapping_sub(self.last) > 80;
        if rested { 0.0 } else { self.speed }
    }

    /// Where the fingers let go: how many workspaces to the right.
    fn ends(&self, before: bool, after: bool, time: u32) -> isize {
        let part = self.part(before, after);
        let speed = self.lets_go(time);
        let free = if part > 0.0 { before } else { after };
        let onward = part * speed > 0.0;
        let far = part.abs() > 0.5 && (onward || speed.abs() < FAST);
        let quick = onward && speed.abs() > FAST;
        if self.across == Some(true) && free && (far || quick) {
            if part > 0.0 { -1 } else { 1 }
        } else {
            0
        }
    }
}

impl State {
    pub fn gesture<B: InputBackend>(&mut self, event: InputEvent<B>) {
        let Some(pointer) = self.seat.get_pointer() else {
            return;
        };
        let serial = SERIAL_COUNTER.next_serial();
        match event {
            InputEvent::GestureSwipeBegin { event } => {
                let (time, fingers) = (Event::time_msec(&event), event.fingers());
                let own = self.swipes.take(fingers) && self.locked.is_none() && self.drag.is_none();
                if own {
                    self.swipe = Some(Swipe::new(fingers, time));
                } else {
                    let begin = GestureSwipeBeginEvent {
                        serial,
                        time,
                        fingers,
                    };
                    pointer.gesture_swipe_begin(self, &begin);
                }
            }
            InputEvent::GestureSwipeUpdate { event } => {
                let (time, delta) = (Event::time_msec(&event), event.delta());
                if let Some(swipe) = &mut self.swipe {
                    swipe.go(delta, time);
                    self.start_by_swipe();
                    self.follow_fingers();
                } else {
                    pointer.gesture_swipe_update(self, &GestureSwipeUpdateEvent { time, delta });
                }
            }
            InputEvent::GestureSwipeEnd { event } => {
                let (time, cancelled) = (Event::time_msec(&event), event.cancelled());
                if let Some(swipe) = self.swipe.take() {
                    let (before, after) = self.beside();
                    let slides = self.swipes.slide(swipe.fingers);
                    let by = if cancelled || !slides {
                        0
                    } else {
                        swipe.ends(before, after, time)
                    };
                    self.show_workspace(self.workspace.saturating_add_signed(by));
                    self.throw_windows(swipe.lets_go(time));
                } else {
                    let end = GestureSwipeEndEvent {
                        serial,
                        time,
                        cancelled,
                    };
                    pointer.gesture_swipe_end(self, &end);
                }
            }
            InputEvent::GesturePinchBegin { event } => {
                let begin = GesturePinchBeginEvent {
                    serial,
                    time: Event::time_msec(&event),
                    fingers: event.fingers(),
                };
                pointer.gesture_pinch_begin(self, &begin);
            }
            InputEvent::GesturePinchUpdate { event } => {
                let update = GesturePinchUpdateEvent {
                    time: Event::time_msec(&event),
                    delta: event.delta(),
                    scale: event.scale(),
                    rotation: event.rotation(),
                };
                pointer.gesture_pinch_update(self, &update);
            }
            InputEvent::GesturePinchEnd { event } => {
                let end = GesturePinchEndEvent {
                    serial,
                    time: Event::time_msec(&event),
                    cancelled: event.cancelled(),
                };
                pointer.gesture_pinch_end(self, &end);
            }
            InputEvent::GestureHoldBegin { event } => {
                let begin = GestureHoldBeginEvent {
                    serial,
                    time: Event::time_msec(&event),
                    fingers: event.fingers(),
                };
                pointer.gesture_hold_begin(self, &begin);
            }
            InputEvent::GestureHoldEnd { event } => {
                let end = GestureHoldEndEvent {
                    serial,
                    time: Event::time_msec(&event),
                    cancelled: event.cancelled(),
                };
                pointer.gesture_hold_end(self, &end);
            }
            _ => {}
        }
    }

    /// Tells the shell once when the fingers went far enough.
    fn start_by_swipe(&mut self) {
        let on = self.swipes.on;
        if let Some(swipe) = &mut self.swipe
            && !swipe.done
            && let Some(way) = swipe.way().filter(|way| on[*way])
        {
            swipe.done = true;
            self.tell_shell(&News::Swiped { way });
        }
    }

    /// Whether there is a workspace before and after this one.
    fn beside(&self) -> (bool, bool) {
        (self.workspace > 0, self.workspace + 1 < self.workspaces)
    }

    /// Lets the windows of both workspaces go on as fast as the fingers were.
    fn throw_windows(&mut self, speed: f64) {
        for index in 0..self.windows.len() {
            let area = self.windows[index].area;
            let wide = self.whole(self.monitor_of(area)).size.w;
            let motion = self.windows[index].motion.as_mut();
            if let Some(motion) = motion.filter(|motion| motion.slides()) {
                motion.throw(speed * 1000.0 / WHOLE * f64::from(wide));
            }
        }
    }

    /// Holds the windows where the fingers have them.
    fn follow_fingers(&mut self) {
        let Some(swipe) = self.swipe else { return };
        if !self.swipes.slide(swipe.fingers) {
            return;
        }
        let (before, after) = self.beside();
        let (part, now) = (swipe.part(before, after), Instant::now());
        for index in 0..self.windows.len() {
            let managed = &self.windows[index];
            let Some(own) = managed.workspace.filter(|_| managed.in_use()) else {
                continue;
            };
            let steps = own as f64 - self.workspace as f64;
            if steps.abs() > 1.0 {
                continue;
            }
            let wide = self.whole(self.monitor_of(managed.area)).size.w;
            let at = managed
                .real()
                .beside(((steps + part) * f64::from(wide)).round() as i32);
            self.windows[index].motion = Some(Motion::held(now, at));
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Goes that far in so many steps of 10 milliseconds.
    fn swipe(x: f64, y: f64, steps: u32) -> Swipe {
        let mut swipe = Swipe::new(3, 0);
        let by = Point::from((x / f64::from(steps), y / f64::from(steps)));
        for step in 1..=steps {
            swipe.go(by, step * 10);
        }
        swipe
    }

    #[test]
    fn half_the_way_decides() {
        // Slowly, so only the way counts.
        let far = swipe(-240.0, 10.0, 100);
        assert!((far.part(true, true) + 0.6).abs() < 0.001);
        assert_eq!(far.ends(true, true, 1010), 1);
        assert_eq!(swipe(240.0, 10.0, 100).ends(true, true, 1010), -1);
        assert_eq!(swipe(-160.0, 0.0, 100).ends(true, true, 1010), 0);
    }

    #[test]
    fn a_quick_flick_needs_no_long_way() {
        let flick = swipe(-90.0, 5.0, 8);
        assert_eq!(flick.ends(true, true, 85), 1);
        // The fingers rested before they let go.
        assert_eq!(flick.ends(true, true, 400), 0);
    }

    #[test]
    fn turning_around_takes_it_back() {
        let mut swipe = swipe(-300.0, 0.0, 60);
        for step in 61..=65 {
            swipe.go((15.0, 0.0).into(), step * 10);
        }
        assert!(swipe.part(true, true) < -0.5);
        assert_eq!(swipe.ends(true, true, 655), 0);
    }

    #[test]
    fn it_gives_a_little_where_nothing_is() {
        let far = swipe(-1000.0, 0.0, 100);
        assert_eq!(far.part(true, true), -1.0);
        let spring = far.part(true, false);
        assert!(spring < -0.1 && spring > -SPRING);
        assert_eq!(far.ends(true, false, 1010), 0);
    }

    #[test]
    fn up_and_down_is_something_else() {
        let up = swipe(-60.0, -200.0, 20);
        assert_eq!((up.part(true, true), up.ends(true, true, 205)), (0.0, 0));
        // Not clear yet.
        assert_eq!(swipe(-5.0, 0.0, 2).part(true, true), 0.0);
    }

    #[test]
    fn every_way_has_its_number() {
        let way = |fingers, x, y| {
            let swipe = swipe(x, y, 20);
            Swipe { fingers, ..swipe }.way()
        };
        assert_eq!(way(3, 10.0, -120.0), Some(0));
        assert_eq!(way(3, 10.0, 120.0), Some(1));
        // Three fingers sideways are for the workspaces.
        assert_eq!(way(3, 200.0, 0.0), None);
        assert_eq!(way(4, 0.0, -120.0), Some(2));
        assert_eq!(way(4, 0.0, 120.0), Some(3));
        assert_eq!(way(4, -120.0, 5.0), Some(4));
        assert_eq!(way(4, 120.0, 5.0), Some(5));
        assert_eq!(way(4, 0.0, -60.0), None);
        assert_eq!(way(4, 3.0, 0.0), None);
    }

    #[test]
    fn apps_get_the_swipes_that_nobody_wants() {
        let mut swipes = Swipes::default();
        assert!(swipes.take(3) && swipes.take(4) && !swipes.take(2) && !swipes.take(5));
        assert!(swipes.slide(3) && swipes.slide(4));
        swipes.on[5] = true;
        assert!(swipes.slide(3) && !swipes.slide(4));
        swipes.workspaces = false;
        assert!(!swipes.take(3) && swipes.take(4) && !swipes.slide(3));
        swipes.on = [true, false, false, false, false, false];
        assert!(swipes.take(3) && !swipes.take(4));
    }
}
