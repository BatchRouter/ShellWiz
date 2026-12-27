//! What people chose about windows: which one the pointer picks, what a click
//! on a header does, how a window is dragged from anywhere, and where a new one
//! opens.

use std::time::Duration;

use smithay::{
    backend::input::MouseButton,
    desktop::Window,
    reexports::calloop::{
        RegistrationToken,
        timer::{TimeoutAction, Timer},
    },
    utils::{Logical, Point, Size},
};

use crate::{
    handlers::Focus,
    input::Under,
    layout::{self, Area},
    messages::{Choosing, DragWith, Habits, OnHeader, Opening, Role},
    state::State,
    windows::Mode,
};

/// So long after the first click the second one still belongs to it.
const DOUBLE: u32 = 400;
/// So far from the first click the second one may be.
const SAME_PLACE: f64 = 5.0;
/// So long the pointer stays on a window before it comes to the front.
const REST: Duration = Duration::from_millis(400);

#[derive(Default)]
pub struct Chosen {
    pub habits: Habits,
    pub opening: Opening,
    click: Option<Click>,
    /// Brings the window under the pointer to the front.
    raising: Option<RegistrationToken>,
}

/// The last click on a header.
#[derive(Clone, Copy)]
struct Click {
    at: Point<f64, Logical>,
    time: u32,
    /// It was the second one, so a third one means nothing.
    double: bool,
}

impl Click {
    fn goes_with(&self, at: Point<f64, Logical>, time: u32) -> bool {
        let by = at - self.at;
        let near = by.x.abs() <= SAME_PLACE && by.y.abs() <= SAME_PLACE;
        near && time.wrapping_sub(self.time) < DOUBLE
    }
}

fn window_of(under: &Under) -> Option<&Window> {
    match under {
        Under::Surface(_, _, Some(Focus::Window(window)))
        | Under::Header(window)
        | Under::Edge(window, _) => Some(window),
        _ => None,
    }
}

impl State {
    /// A button went down on a header.
    pub fn press_header(&mut self, window: &Window, button: Option<MouseButton>, time: u32) {
        let Some(index) = self.find(window) else {
            return;
        };
        let habits = self.chosen.habits;
        let what = match button {
            Some(MouseButton::Left) => {
                let at = self.pointer;
                let last = self.chosen.click.take();
                let last = last.filter(|click| click.goes_with(at, time));
                if self.windows[index].frame.over_buttons() {
                    self.windows[index].frame.press();
                    return;
                }
                let double = last.is_some();
                self.chosen.click = Some(Click { at, time, double });
                match last {
                    None => {
                        self.windows[index].frame.press();
                        return;
                    }
                    Some(last) if last.double => return,
                    Some(_) => habits.double,
                }
            }
            Some(MouseButton::Middle) => habits.middle,
            Some(MouseButton::Right) => habits.right,
            _ => return,
        };
        self.on_header(index, what);
    }

    fn on_header(&mut self, index: usize, what: OnHeader) {
        let managed = &mut self.windows[index];
        match what {
            OnHeader::Nothing => {}
            OnHeader::Size => {
                let large = managed.mode == Mode::Maximized;
                self.show_as(index, if large { Mode::Normal } else { Mode::Maximized });
            }
            OnHeader::Wide | OnHeader::Tall => {
                let own = managed.outer();
                let free = self.free(self.monitor_of(own));
                let filled = layout::along(own, free, what == OnHeader::Wide);
                if filled == own && self.windows[index].before.is_some() {
                    self.restore(index);
                } else {
                    self.snap(index, filled);
                }
            }
            OnHeader::Minimize => self.minimize(index),
            OnHeader::Behind => self.put_behind(index),
            OnHeader::Menu => self.tell_menu(index, false),
        }
    }

    /// Puts a window behind all others.
    fn put_behind(&mut self, index: usize) {
        self.part_ways(index);
        let managed = self.windows.remove(index);
        self.windows.insert(0, managed);
        let surfaces: Vec<_> = self
            .windows
            .iter()
            .rev()
            .filter_map(|managed| managed.window.x11_surface().cloned())
            .collect();
        if let Some(xwm) = &mut self.xwm {
            let _ = xwm.update_stacking_order_upwards(surfaces.iter());
        }
        self.focus_next();
        self.dirty = true;
    }

    /// Drags a window without its header, while the chosen key is held.
    /// Returns whether the button is used up.
    pub fn drag_from_anywhere(&mut self, under: &Under, button: Option<MouseButton>) -> bool {
        let held = self.held();
        let holds = match self.chosen.habits.drag_with {
            DragWith::Nothing => false,
            DragWith::Super => held.logo,
            DragWith::Alt => held.alt,
            DragWith::Ctrl => held.ctrl,
        };
        let Some(window) = window_of(under).filter(|_| holds && !self.button_down()) else {
            return false;
        };
        let Some(index) = self.find(window) else {
            return false;
        };
        let managed = &self.windows[index];
        if managed.role != Role::App || managed.mode == Mode::Fullscreen {
            return false;
        }
        match button {
            Some(MouseButton::Left) => self.start_move(index),
            Some(MouseButton::Right) => {
                let edges = layout::closest_corner(managed.area, self.pointer);
                self.start_resize(window, edges);
            }
            _ => return false,
        }
        if let (Some(drag), Some(button)) = (&mut self.drag, button) {
            drag.button = button;
        }
        true
    }

    /// Somebody moved the pointer, which can pick a window on its way.
    pub fn pick(&mut self) {
        let choosing = self.chosen.habits.choosing;
        let busy = self.locked.is_some() || self.switching || self.drag.is_some();
        if choosing == Choosing::Click || busy || self.button_down() || !self.may_leave() {
            return;
        }
        let under = self.under(self.pointer);
        let found = window_of(&under).cloned();
        let role = found.as_ref().and_then(|window| self.find(window));
        match (found, role.map(|index| self.windows[index].role)) {
            (Some(window), Some(Role::App)) if !self.is_active(&window) => {
                self.set_focus(Some(Focus::Window(window)));
                self.raise_soon();
            }
            (None, None) | (_, Some(Role::Desktop))
                if choosing == Choosing::Always
                    && self.focus.is_some()
                    && matches!(under, Under::Nothing | Under::Surface(_, _, Some(_))) =>
            {
                self.set_focus(None);
            }
            _ => {}
        }
    }

    /// An open panel or menu keeps the keyboard until it is closed.
    fn may_leave(&self) -> bool {
        match &self.focus {
            None => true,
            Some(Focus::Window(window)) => self
                .find(window)
                .is_none_or(|index| matches!(self.windows[index].role, Role::App | Role::Desktop)),
            Some(_) => false,
        }
    }

    fn raise_soon(&mut self) {
        if let Some(timer) = self.chosen.raising.take() {
            self.handle.remove(timer);
        }
        if !self.chosen.habits.raise {
            return;
        }
        let timer = Timer::from_duration(REST);
        let added = self.handle.insert_source(timer, |_, (), state| {
            state.chosen.raising = None;
            if let Some(Focus::Window(window)) = state.focus.clone()
                && state.may_leave()
                && state.drag.is_none()
            {
                state.activate(Some(window));
            }
            TimeoutAction::Drop
        });
        self.chosen.raising = added.ok();
    }

    /// Whether no other app can be in front of this one.
    pub fn in_front(&self, index: usize) -> bool {
        let mut above = self.windows[index + 1..].iter();
        above.all(|other| !other.visible() || other.role != Role::App)
    }

    /// Where a new window of this size opens.
    pub fn opens_at(
        &self,
        index: usize,
        free: Area,
        size: Size<i32, Logical>,
    ) -> Point<i32, Logical> {
        let owner = self.above_of(index).map(|owner| &self.windows[owner]);
        if let Some(owner) = owner.filter(|owner| owner.visible()) {
            // A question stands over the window that asks it.
            let own = owner.outer().to_f64();
            let middle = own.loc + own.size.downscale(2.0).to_point();
            return layout::open_around(free, size, middle);
        }
        let others = self.windows.iter().filter(|other| other.visible());
        match self.chosen.opening {
            Opening::Middle => layout::open_at(free, size, others.count()),
            Opening::Pointer => layout::open_around(free, size, self.pointer),
            Opening::Room => {
                let apps = others.filter(|other| other.role == Role::App);
                let areas: Vec<_> = apps.map(|other| other.outer()).collect();
                layout::open_with_room(free, size, &areas)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_click_is_soon_and_in_the_same_place() {
        let first = Click {
            at: (100.0, 20.0).into(),
            time: u32::MAX - 100,
            double: false,
        };
        // The clock starts over.
        assert!(first.goes_with((103.0, 21.0).into(), 150));
        assert!(!first.goes_with((103.0, 21.0).into(), 350));
        assert!(!first.goes_with((140.0, 20.0).into(), 50));
    }
}
