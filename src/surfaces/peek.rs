//! Resting on a preview shows only its window. Our own window manager draws
//! that. Other window managers cannot fade the windows of apps.
use std::time::{Duration, Instant};

/// So long the pointer rests on a preview before the peek begins.
const REST: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct Peek {
    resting: Option<(isize, Instant)>,
    shown: Option<isize>,
}

impl Peek {
    /// Takes the window whose preview is under the pointer. Returns how long it
    /// has to stay there until something happens.
    pub fn over(&mut self, now: Instant, window: Option<isize>) -> Option<Duration> {
        let Some(window) = window else {
            self.resting = None;
            self.show(None);
            return None;
        };
        // Once it has begun, the next preview changes the window at once.
        if self.shown.is_none() {
            let (_, since) =
                *self
                    .resting
                    .insert(match self.resting.filter(|(last, _)| *last == window) {
                        Some(resting) => resting,
                        None => (window, now),
                    });
            let left = REST.saturating_sub(now.duration_since(since));
            if !left.is_zero() {
                return Some(left);
            }
        }
        self.show(Some(window));
        None
    }

    /// The window is chosen. Choosing it ends the peek in the same step, so
    /// that nothing flashes in between.
    pub fn hand_over(&mut self) {
        self.resting = None;
        self.shown = None;
    }

    fn show(&mut self, window: Option<isize>) {
        if self.shown != window {
            self.shown = window;
            ask(window);
        }
    }
}

impl Drop for Peek {
    fn drop(&mut self) {
        self.show(None);
    }
}

#[cfg(target_os = "linux")]
fn ask(window: Option<isize>) {
    use crate::wm::ours::{self, Ask};
    let id = window.and_then(|id| u64::try_from(id).ok());
    if let Some(Err(error)) = ours::get().map(|ours| ours.ask(&Ask::Peek { id })) {
        crate::log(&error);
    }
}

#[cfg(not(target_os = "linux"))]
fn ask(_window: Option<isize>) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_peek_begins_after_a_rest_and_ends_at_once() {
        let start = Instant::now();
        let mut peek = Peek::default();
        assert_eq!(peek.over(start, Some(1)), Some(REST));
        assert_eq!(peek.over(start + REST / 2, Some(2)), Some(REST));
        assert_eq!(peek.shown, None);
        assert_eq!(peek.over(start + REST * 2, Some(2)), None);
        assert_eq!(peek.shown, Some(2));
        // The next preview needs no rest.
        assert_eq!(peek.over(start + REST * 2, Some(3)), None);
        assert_eq!(peek.shown, Some(3));
        assert_eq!(peek.over(start + REST * 2, None), None);
        assert_eq!(peek.shown, None);
        assert_eq!(peek.over(start + REST * 3, Some(3)), Some(REST));
    }

    #[test]
    fn a_chosen_window_is_handed_over() {
        let start = Instant::now();
        let mut peek = Peek::default();
        peek.over(start, Some(1));
        peek.over(start + REST, Some(1));
        peek.hand_over();
        assert_eq!((peek.shown, peek.resting), (None, None));
    }
}
