//! Tells the shell when the pointer rests in a corner of the screen.

use std::time::{Duration, Instant};

use smithay::reexports::calloop::{
    RegistrationToken,
    timer::{TimeoutAction, Timer},
};

use crate::{
    link::bounds,
    messages::News,
    state::State,
    watch::{Next, Watch, corner},
};

#[derive(Default)]
pub struct Corners {
    /// Those that do something.
    on: [bool; 4],
    /// The pointer has to stay this long.
    rest: Duration,
    watch: Watch,
    timer: Option<RegistrationToken>,
}

impl Corners {
    pub fn choose(&mut self, on: [bool; 4], rest: Duration) {
        (self.on, self.rest) = (on, rest);
    }
}

impl State {
    /// After every movement and click of the pointer.
    pub fn look_at_corner(&mut self) {
        if let Some(timer) = self.corners.timer.take() {
            self.handle.remove(timer);
        }
        if !self.corners.on.contains(&true) {
            return;
        }
        let areas: Vec<_> = self.areas().into_iter().map(bounds).collect();
        let here = corner(&areas, self.pointer.x, self.pointer.y)
            .filter(|corner| self.corners.on[*corner] && self.locked.is_none());
        let pressed = self.seat.get_pointer();
        let held = self.drag.is_some()
            || pressed.is_some_and(|pointer| pointer.is_grabbed())
            || self.windows.iter().any(|managed| managed.frame.held());
        let rest = self.corners.rest;
        match self.corners.watch.look(here, held, rest, Instant::now()) {
            Next::Nothing => {}
            Next::Start(corner) => self.tell_shell(&News::Corner { corner }),
            Next::Wait(left) => {
                let timer = Timer::from_duration(left);
                let added = self.handle.insert_source(timer, |_, (), state| {
                    state.corners.timer = None;
                    state.look_at_corner();
                    TimeoutAction::Drop
                });
                self.corners.timer = added.ok();
            }
        }
    }
}
