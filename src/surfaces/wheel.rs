//! The wheel over an app on the taskbar changes its windows.
use eframe::egui::{Event, InputState, MouseWheelUnit};
use serde::{Deserialize, Serialize};

/// What the middle button does on an app of the taskbar.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum MiddleClick {
    #[default]
    Open,
    Close,
    Nothing,
}

/// How far the wheel or the fingers move for one window.
const STEP: f32 = 40.0;
/// The shortest time from one window to the next.
const REST: f64 = 0.12;
/// After a pause this long, everything starts anew.
const PAUSE: f64 = 0.6;

/// How far the wheel turned in this frame, in points. Down is positive.
pub(super) fn turned(input: &InputState) -> f32 {
    input.events.iter().map(points).sum()
}

fn points(event: &Event) -> f32 {
    match event {
        Event::MouseWheel {
            unit,
            delta,
            modifiers,
            ..
        } if !modifiers.command => match unit {
            MouseWheelUnit::Point => -delta.y,
            MouseWheelUnit::Line | MouseWheelUnit::Page => -delta.y * STEP,
        },
        _ => 0.0,
    }
}

#[derive(Default)]
pub(super) struct Wheel {
    app: String,
    collected: f32,
    heard: f64,
    changed: f64,
    /// The window that was chosen last, which the system may not have told of yet.
    chosen: Option<isize>,
}

impl Wheel {
    /// Collects the movement over `app`. One step to the next or to the
    /// previous window when enough has come together.
    pub(super) fn turn(&mut self, app: &str, points: f32, now: f64) -> Option<isize> {
        if app != self.app || now - self.heard > PAUSE {
            *self = Self {
                app: app.to_owned(),
                changed: f64::NEG_INFINITY,
                ..Self::default()
            };
        }
        self.heard = now;
        // What comes too soon is dropped, so that nothing runs on afterwards.
        if now - self.changed < REST {
            return None;
        }
        if self.collected * points < 0.0 {
            self.collected = 0.0;
        }
        self.collected += points;
        // Parts of a notch do not add up to exactly one.
        if self.collected.abs() < STEP - 0.01 {
            return None;
        }
        let step = self.collected.signum() as isize;
        self.collected = 0.0;
        self.changed = now;
        Some(step)
    }

    /// The window to go to, in an order that does not change with their use.
    /// Nothing when the only window is already in front.
    pub(super) fn window(
        &mut self,
        mut windows: Vec<isize>,
        active: isize,
        step: isize,
    ) -> Option<isize> {
        windows.sort_unstable();
        let current = self
            .chosen
            .filter(|id| windows.contains(id))
            .unwrap_or(active);
        let count = windows.len() as isize;
        let next = match windows.iter().position(|id| *id == current) {
            Some(index) => (index as isize + step).rem_euclid(count),
            None if step > 0 => 0,
            None => count - 1,
        };
        let next = windows.get(usize::try_from(next).ok()?).copied()?;
        self.chosen = Some(next);
        (next != active || count > 1).then_some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_is_one_window_and_small_steps_add_up() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.turn("a", 40.0, 1.0), Some(1));
        assert_eq!(wheel.turn("a", -40.0, 2.0), Some(-1));
        let steps: Vec<_> = (0..10)
            .filter_map(|n| wheel.turn("a", 8.0, 3.0 + f64::from(n) * 0.01))
            .collect();
        assert_eq!(steps, [1]);
    }

    #[test]
    fn a_fast_swipe_does_not_run_through_all_windows() {
        let mut wheel = Wheel::default();
        // Two seconds of a swipe, far more than one window in every frame.
        let steps = (0..125)
            .filter_map(|n| wheel.turn("a", 90.0, f64::from(n) * 0.016))
            .count();
        assert!((14..=17).contains(&steps), "{steps}");
        // Another app starts with nothing collected.
        assert_eq!(wheel.turn("b", 30.0, 2.0), None);
        assert_eq!(wheel.turn("c", 30.0, 2.01), None);
    }

    #[test]
    fn windows_come_in_the_same_order_however_they_are_listed() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.window(vec![30, 10, 20], 10, 1), Some(20));
        // The system still says that the first one is in front.
        assert_eq!(wheel.window(vec![20, 30, 10], 10, 1), Some(30));
        assert_eq!(wheel.window(vec![20, 30, 10], 30, 1), Some(10));
        assert_eq!(Wheel::default().window(vec![20, 10], 99, -1), Some(20));
        assert_eq!(Wheel::default().window(vec![7], 7, 1), None);
        assert_eq!(Wheel::default().window(vec![7], 8, 1), Some(7));
        assert_eq!(Wheel::default().window(Vec::new(), 8, 1), None);
    }
}
