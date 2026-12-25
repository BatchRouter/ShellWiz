//! Only one window shows while the pointer rests on its preview. Only the
//! picture changes: order, focus, sizes and minimized windows stay as they are.

use std::time::{Duration, Instant};

use crate::{messages::Role, motion, state::State};

const FADE: Duration = Duration::from_millis(150);
/// So much of the other windows stays.
const FAINT: f32 = 0.08;

#[derive(Clone, Copy, Debug)]
pub struct Peek {
    /// The window that shows.
    pub id: u64,
    /// The program that asked. The peek ends with its connection.
    by: u32,
    since: Instant,
}

impl Peek {
    /// From one window to the next, the others stay faded as they are.
    fn to(last: Option<Self>, id: u64, by: u32, now: Instant) -> Self {
        let since = last.map_or(now, |last| last.since);
        Self { id, by, since }
    }

    pub fn fades(&self, now: Instant) -> bool {
        motion::on() && now.saturating_duration_since(self.since) < FADE
    }

    /// How much of this window can still be seen, 1 for all.
    pub fn faint(&self, id: u64, now: Instant) -> f32 {
        if id == self.id {
            return 1.0;
        }
        let passed = now.saturating_duration_since(self.since);
        let part = if motion::on() {
            (passed.as_secs_f32() / FADE.as_secs_f32()).min(1.0)
        } else {
            1.0
        };
        1.0 - (1.0 - FAINT) * part
    }
}

/// Puts the peeked window over the other apps and under what is above them.
/// `order` has the uppermost first.
fn lift(order: &mut Vec<usize>, peeked: usize, below: impl Fn(usize) -> bool) {
    order.retain(|index| *index != peeked);
    let at = order.iter().position(|index| below(*index));
    order.insert(at.unwrap_or(order.len()), peeked);
}

impl State {
    /// Shows only the window `id`, or all of them again.
    pub fn peek_at(&mut self, id: Option<u64>, by: u32) {
        let known = |id| self.windows.iter().any(|managed| managed.id == id);
        self.peek = match id.filter(|id| known(*id)) {
            Some(id) => Some(Peek::to(self.peek, id, by, Instant::now())),
            // Another taskbar may be peeking by now.
            None => self.peek.filter(|peek| id.is_none() && peek.by != by),
        };
        self.dirty = true;
    }

    /// Ends a peek whose window or asker is gone.
    pub fn update_peek(&mut self) {
        let Some(peek) = self.peek else {
            return;
        };
        let window = self.windows.iter().any(|managed| managed.id == peek.id);
        if !window || !self.link.has(peek.by) {
            self.peek = None;
            self.dirty = true;
        }
    }

    /// What to draw on this screen: a peeked window shows in its place, also
    /// when it is minimized, covered or on another workspace.
    pub fn peeked_order(&self, monitor: usize, mut order: Vec<usize>) -> Vec<usize> {
        let here = self.monitors[monitor].area;
        let peeked = self.peek.and_then(|peek| {
            self.windows.iter().position(|managed| {
                managed.id == peek.id && managed.placed && managed.outer().overlaps(here)
            })
        });
        if let Some(peeked) = peeked {
            lift(&mut order, peeked, |index| {
                matches!(self.windows[index].role, Role::App | Role::Desktop)
            });
        }
        order
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_others_fade_and_the_next_window_does_not_start_again() {
        let start = Instant::now();
        let peek = Peek::to(None, 1, 7, start);
        assert_eq!(peek.faint(1, start), 1.0);
        assert_eq!(peek.faint(2, start), 1.0);
        assert!(peek.fades(start) && !peek.fades(start + FADE));
        let half = peek.faint(2, start + FADE / 2);
        assert!(half > 0.5 && half < 0.6, "{half}");
        assert!((peek.faint(2, start + FADE) - FAINT).abs() < 0.001);
        let next = Peek::to(Some(peek), 2, 7, start + FADE);
        assert_eq!(next.faint(2, start + FADE), 1.0);
        assert!((next.faint(1, start + FADE) - FAINT).abs() < 0.001);
        assert!(!next.fades(start + FADE));
    }

    #[test]
    fn the_peeked_window_is_over_the_apps_and_under_the_bar() {
        // 9 is a bar, 5, 4 and 3 are apps.
        let apps = |index| index < 9;
        for (before, after) in [
            (vec![9, 5, 4, 3], vec![9, 3, 5, 4]),
            // Minimized, so it was not in the list.
            (vec![9, 5, 4], vec![9, 3, 5, 4]),
            (vec![9], vec![9, 3]),
        ] {
            let mut order = before;
            lift(&mut order, 3, apps);
            assert_eq!(order, after);
        }
    }
}
