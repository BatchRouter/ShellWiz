//! Pointer dwell state for the non-activating taskbar preview.
use std::time::{Duration, Instant};

const OPEN: Duration = Duration::from_millis(350);
const SWITCH: Duration = Duration::from_millis(155);
const LEAVE: Duration = Duration::from_millis(310);

#[derive(Default)]
pub struct Hover {
    candidate: Option<(String, Instant)>,
    left_at: Option<Instant>,
    dismissed: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Change {
    Open(String, f32),
    Close,
    Wait(Duration),
    None,
}

impl Hover {
    pub fn dismiss(&mut self, current: Option<&str>) {
        self.dismissed = current.map(str::to_owned);
        self.candidate = None;
        self.left_at = None;
    }

    pub fn update(
        &mut self,
        now: Instant,
        group: Option<(String, f32)>,
        current: Option<&str>,
        over_panel: bool,
    ) -> Change {
        if let Some((key, x)) = group {
            self.left_at = None;
            if self.dismissed.as_ref() == Some(&key) || current == Some(&key) {
                self.candidate = None;
                return Change::None;
            }
            self.dismissed = None;
            let wait = if current.is_some() { SWITCH } else { OPEN };
            if self.candidate.as_ref().is_none_or(|(last, _)| *last != key) {
                self.candidate = Some((key.clone(), now));
            }
            let elapsed = now.duration_since(self.candidate.as_ref().unwrap().1);
            if elapsed >= wait {
                self.candidate = None;
                return Change::Open(key, x);
            }
            return Change::Wait(wait - elapsed);
        }
        self.candidate = None;
        self.dismissed = None;
        if current.is_none() || over_panel {
            self.left_at = None;
            return Change::None;
        }
        let elapsed = now.duration_since(*self.left_at.get_or_insert(now));
        if elapsed < LEAVE {
            Change::Wait(LEAVE - elapsed)
        } else {
            self.left_at = None;
            Change::Close
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn group(name: &str) -> Option<(String, f32)> {
        Some((name.into(), 100.0))
    }

    #[test]
    fn short_passes_never_show_and_switching_groups_resets_the_timer() {
        let start = Instant::now();
        let mut h = Hover::default();
        assert_eq!(h.update(start, group("a"), None, false), Change::Wait(OPEN));
        assert_eq!(
            h.update(start + OPEN / 2, group("b"), None, false),
            Change::Wait(OPEN)
        );
        assert_eq!(h.update(start + OPEN, None, None, false), Change::None);
        h.update(start + OPEN, group("a"), None, false);
        assert_eq!(
            h.update(start + OPEN * 2, group("a"), None, false),
            Change::Open("a".into(), 100.)
        );
        assert_eq!(
            h.update(start + OPEN * 2, group("b"), Some("a"), false),
            Change::Wait(SWITCH)
        );
        assert_eq!(
            h.update(start + OPEN * 2 + SWITCH, group("b"), Some("a"), false),
            Change::Open("b".into(), 100.)
        );
    }

    #[test]
    fn crossing_the_transparent_gap_and_dismissing_over_an_icon() {
        let now = Instant::now();
        let mut h = Hover::default();
        assert_eq!(h.update(now, None, Some("a"), false), Change::Wait(LEAVE));
        assert_eq!(
            h.update(now + LEAVE / 2, None, Some("a"), true),
            Change::None
        );
        assert_eq!(
            h.update(now + LEAVE * 4, None, Some("a"), true),
            Change::None
        );
        h.update(now + LEAVE * 5, None, Some("a"), false);
        assert_eq!(
            h.update(now + LEAVE * 6, None, Some("a"), false),
            Change::Close
        );
        h.dismiss(Some("a"));
        assert_eq!(h.update(now, group("a"), None, false), Change::None);
        h.update(now, None, None, false);
        assert_eq!(h.update(now, group("a"), None, false), Change::Wait(OPEN));
    }
}
