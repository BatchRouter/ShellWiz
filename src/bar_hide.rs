//! When a taskbar that hides itself is on the screen, and what the system
//! has to know about it.
use crate::model::HideBar;
#[cfg(target_os = "linux")]
use eframe::egui::Rect;
use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, Ordering},
};

/// What stays of a hidden bar at the edge of the screen.
pub const STRIP: f32 = 2.0;
/// The pointer rests this long at the edge before the bar comes back.
const REST: f64 = 0.1;
/// The bar stays this long after the pointer has left it.
const LEAVE: f64 = 0.4;
/// A bar that a finger asked for stays this long.
const SUMMONED_FOR: f64 = 4.0;
/// Times that add up to a hair less than their sum still count.
const EARLY: f64 = 0.001;

/// What matters in one frame.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub mode: HideBar,
    /// How far the pointer is inside the screen edge of the bar, while it is
    /// beside it.
    pub above: Option<f32>,
    /// Something that belongs to the bar is open or in the hand, or an app
    /// asks for attention.
    pub held: bool,
    /// A window is maximized or in the bar's place.
    pub covered: bool,
}

#[derive(Default)]
pub struct Hider {
    hidden: bool,
    rest: Option<f64>,
    away: Option<f64>,
    /// A finger asked for the bar, until then.
    until: Option<f64>,
}

impl Hider {
    pub fn hidden(&self) -> bool {
        self.hidden
    }

    /// Brings the bar back without a pointer at its edge.
    pub fn summon(&mut self, now: f64) {
        *self = Self {
            until: Some(now + SUMMONED_FOR),
            ..Self::default()
        };
    }

    /// Returns after how many seconds it has to look again.
    pub fn update(&mut self, seen: Seen, height: f32, now: f64) -> Option<f64> {
        let may_hide = match seen.mode {
            HideBar::Never => false,
            HideBar::Always => true,
            HideBar::Covered => seen.covered,
        };
        if !may_hide || seen.held {
            *self = Self::default();
            return None;
        }
        if let Some(until) = self.until {
            if until - now > EARLY {
                return Some(until - now);
            }
            self.until = None;
        }
        let (reach, since, wait) = if self.hidden {
            self.away = None;
            (STRIP, &mut self.rest, REST)
        } else {
            self.rest = None;
            (height, &mut self.away, LEAVE)
        };
        let near = seen.above.is_some_and(|above| above <= reach);
        // Hidden, the pointer has to be there. Shown, it has to be gone.
        if near != self.hidden {
            *since = None;
            return None;
        }
        let left = *since.get_or_insert(now) + wait - now;
        if left > EARLY {
            return Some(left);
        }
        self.hidden = !self.hidden;
        (self.rest, self.away) = (None, None);
        None
    }
}

thread_local! {
    static SLID: Cell<(f32, f32)> = const { Cell::new((0.0, f32::MAX)) };
    static FREES: Cell<Option<bool>> = const { Cell::new(None) };
}
static COVERED: AtomicBool = AtomicBool::new(false);
static ATTENTION: AtomicBool = AtomicBool::new(false);
static HIDDEN: AtomicBool = AtomicBool::new(false);
static SUMMONED: AtomicBool = AtomicBool::new(false);

/// What the taskbar says after it has looked.
pub fn note_hidden(hidden: bool) {
    HIDDEN.store(hidden, Ordering::Relaxed);
}

#[cfg(target_os = "linux")]
pub fn hidden() -> bool {
    HIDDEN.load(Ordering::Relaxed)
}

/// Asks the taskbar to come back, for a finger from the edge.
#[cfg(target_os = "linux")]
pub fn summon() {
    SUMMONED.store(true, Ordering::Relaxed);
}

/// Whether that was asked for since the taskbar looked last.
pub fn take_summons() -> bool {
    SUMMONED.swap(false, Ordering::Relaxed)
}

/// What the taskbar has drawn: how far it has left the screen, how long it is,
/// and whether the room of other windows has to be free.
pub fn drawn(slid: f32, length: f32, frees: bool) {
    SLID.set((slid, length));
    FREES.set(Some(frees));
}

/// Where the bar is in a window of this size, in points. Part of it can be
/// off the window.
#[cfg(target_os = "linux")]
pub fn place(window: Rect) -> Rect {
    let (slid, length) = SLID.get();
    let dock = crate::bar_edge::chosen();
    dock.bar(window, length)
        .translate(dock.out() * slid.round())
}

/// Where the bar takes the pointer. A floating one that hides takes it in its
/// gap too, or a pointer resting at the screen edge would lose it again.
#[cfg(target_os = "linux")]
pub fn reach(window: Rect) -> Rect {
    let bar = place(window);
    if frees_space() == Some(true) {
        crate::bar_edge::chosen().to_edge(bar)
    } else {
        bar
    }
}

/// Nothing until the bar was drawn once, so that no room is taken and given
/// back right at the start.
#[cfg(target_os = "linux")]
pub fn frees_space() -> Option<bool> {
    FREES.get()
}

pub fn covered() -> bool {
    COVERED.load(Ordering::Relaxed)
}

pub fn attention() -> bool {
    ATTENTION.load(Ordering::Relaxed)
}

/// What the system says about the other windows. True when that is news.
#[cfg(target_os = "linux")]
pub fn heard(covered: bool, attention: bool) -> bool {
    let before = COVERED.swap(covered, Ordering::Relaxed);
    ATTENTION.swap(attention, Ordering::Relaxed) != attention || before != covered
}

/// A window of another app: left, top, right, bottom on the whole desktop.
#[cfg(any(target_os = "linux", test))]
#[derive(Clone, Copy, Debug)]
pub struct Other {
    pub bounds: [i32; 4],
    pub maximized: bool,
    /// Not minimized and on this workspace.
    pub shown: bool,
}

/// Whether a window on the bar's display is maximized or over its place.
#[cfg(any(target_os = "linux", test))]
pub fn covers(screen: [i32; 4], bar: [i32; 4], windows: &[Other]) -> bool {
    let overlap =
        |a: [i32; 4], b: [i32; 4]| a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
    windows.iter().filter(|window| window.shown).any(|window| {
        let [left, top, right, bottom] = window.bounds;
        let (x, y) = ((left + right) / 2, (top + bottom) / 2);
        let here = (screen[0]..screen[2]).contains(&x) && (screen[1]..screen[3]).contains(&y);
        overlap(window.bounds, bar) || (window.maximized && here)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_that_a_finger_asked_for_stays_for_a_while() {
        let mut hider = Hider::default();
        let away = seen(HideBar::Always, None);
        hider.update(away, 48.0, 0.0);
        hider.update(away, 48.0, 1.0);
        assert!(hider.hidden());
        hider.summon(2.0);
        assert!(!hider.hidden());
        assert_eq!(hider.update(away, 48.0, 3.0), Some(3.0));
        assert!(!hider.hidden());
        // Then it leaves as it always does.
        hider.update(away, 48.0, 6.5);
        hider.update(away, 48.0, 7.5);
        assert!(hider.hidden());
    }

    fn seen(mode: HideBar, above: Option<f32>) -> Seen {
        Seen {
            mode,
            above,
            held: false,
            covered: false,
        }
    }

    #[test]
    fn it_leaves_after_the_pointer_and_comes_back_after_a_rest() {
        let mut hider = Hider::default();
        let away = seen(HideBar::Always, None);
        let edge = seen(HideBar::Always, Some(1.0));
        let above = seen(HideBar::Always, Some(20.0));
        assert!(hider.update(away, 48.0, 1.0).is_some());
        assert!(!hider.hidden());
        hider.update(away, 48.0, 1.39);
        assert!(!hider.hidden());
        hider.update(away, 48.0, 1.4);
        assert!(hider.hidden());
        // Passing the edge is not enough, and above the strip is nothing.
        hider.update(edge, 48.0, 2.0);
        hider.update(above, 48.0, 2.05);
        hider.update(edge, 48.0, 2.09);
        assert!(hider.hidden());
        hider.update(edge, 48.0, 2.19);
        assert!(!hider.hidden());
        // It stays while the pointer is on it, and leaving starts anew.
        assert_eq!(hider.update(above, 48.0, 9.0), None);
        hider.update(away, 48.0, 10.0);
        hider.update(above, 48.0, 10.2);
        hider.update(away, 48.0, 10.5);
        assert!(!hider.hidden());
        hider.update(away, 48.0, 10.9);
        assert!(hider.hidden());
    }

    #[test]
    fn it_never_hides_while_it_is_needed() {
        let mut hider = Hider::default();
        for seconds in 0..5 {
            let never = seen(HideBar::Never, None);
            hider.update(never, 48.0, f64::from(seconds));
            assert!(!hider.hidden());
        }
        let held = Seen {
            held: true,
            ..seen(HideBar::Always, None)
        };
        hider.update(seen(HideBar::Always, None), 48.0, 10.0);
        hider.update(held, 48.0, 11.0);
        assert!(!hider.hidden());
        // What was held starts the wait again once it lets go.
        hider.update(seen(HideBar::Always, None), 48.0, 12.0);
        assert!(!hider.hidden());
        hider.update(seen(HideBar::Always, None), 48.0, 12.4);
        assert!(hider.hidden());
        // Something that opens brings it back at once.
        hider.update(held, 48.0, 13.0);
        assert!(!hider.hidden());
    }

    #[test]
    fn with_covering_only_it_follows_the_windows() {
        let mut hider = Hider::default();
        let free = seen(HideBar::Covered, None);
        let covered = Seen {
            covered: true,
            ..free
        };
        hider.update(free, 48.0, 1.0);
        hider.update(free, 48.0, 9.0);
        assert!(!hider.hidden());
        hider.update(covered, 48.0, 10.0);
        hider.update(covered, 48.0, 10.4);
        assert!(hider.hidden());
        hider.update(free, 48.0, 11.0);
        assert!(!hider.hidden());
    }

    #[test]
    fn a_window_covers_the_bar_when_it_is_over_it_or_maximized_there() {
        let screen = [0, 0, 1000, 800];
        let bar = [0, 752, 1000, 800];
        let window = |bounds| Other {
            bounds,
            maximized: false,
            shown: true,
        };
        assert!(!covers(screen, bar, &[window([10, 10, 500, 752])]));
        assert!(covers(screen, bar, &[window([10, 10, 500, 753])]));
        let large = Other {
            maximized: true,
            ..window([0, 0, 1000, 700])
        };
        assert!(covers(screen, bar, &[large]));
        // Maximized on the display beside this one, or out of sight.
        let beside = Other {
            bounds: [1000, 0, 2000, 800],
            ..large
        };
        let minimized = Other {
            shown: false,
            ..large
        };
        assert!(!covers(screen, bar, &[beside, minimized]));
    }
}
