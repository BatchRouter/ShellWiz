//! What a swipe over the touchpad or from an edge of a touch screen starts in
//! our own session. The window manager sees the fingers and says which way they
//! went.
use crate::{
    Action, bar_hide,
    commands::Starts,
    model::{Appearance, HideBar},
    wm::ours::{
        self,
        messages::{Ask, SWIPES, Side},
    },
};
use std::sync::{
    Mutex, PoisonError,
    atomic::{AtomicUsize, Ordering},
};

const NONE: usize = usize::MAX;
static SWIPED: AtomicUsize = AtomicUsize::new(NONE);

/// The window manager calls it this way. The order is the one of `chosen`.
pub fn swiped(way: usize) {
    SWIPED.store(way, Ordering::Release);
    crate::native::wake();
}

static EDGE: AtomicUsize = AtomicUsize::new(NONE);
/// The place of the bottom edge in `from_edges`.
const BOTTOM: usize = 3;

/// The place in `from_edges`. The window manager deals with the top itself.
fn edge(from: Side, low: bool) -> Option<usize> {
    match from {
        Side::Left => Some(0),
        Side::Right => Some(if low { 2 } else { 1 }),
        Side::Bottom => Some(BOTTOM),
        Side::Top => None,
    }
}

/// The window manager says that a finger was drawn in from an edge.
pub fn drawn_in(from: Side, low: bool) {
    if let Some(edge) = edge(from, low) {
        EDGE.store(edge, Ordering::Release);
        crate::native::wake();
    }
}

fn from_edges(look: &Appearance) -> [Starts; 4] {
    [
        look.edge_left,
        look.edge_right_up,
        look.edge_right_down,
        look.edge_bottom,
    ]
}

/// Which edges do something: left, right, bottom and top. At the others a
/// finger stays with the app.
fn edges(look: &Appearance) -> [bool; 4] {
    let [left, up, down, bottom] = from_edges(look).map(|starts| starts.0.is_some());
    let hides = look.hide_bar != HideBar::Never;
    [left, up || down, bottom || hides, look.edge_top]
}

/// Up and down with three fingers, then up, down, left and right with four.
fn chosen(look: &Appearance) -> [Starts; SWIPES] {
    [
        look.swipe_3_up,
        look.swipe_3_down,
        look.swipe_4_up,
        look.swipe_4_down,
        look.swipe_4_left,
        look.swipe_4_right,
    ]
}

/// Tells the window manager which swipes do something, and returns what the
/// last one asks for. It costs next to nothing, so the taskbar asks in every
/// frame.
pub fn follow(look: &Appearance) -> Option<Action> {
    type Told = Option<(bool, [bool; SWIPES])>;
    static TOLD: Mutex<Told> = Mutex::new(None);
    let ours = ours::get()?;
    let chosen = chosen(look);
    let now = (
        look.swipe_workspaces,
        chosen.map(|starts| starts.0.is_some()),
    );
    let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
    if *told != Some(now) {
        let (workspaces, on) = now;
        if ours.ask(&Ask::Swipes { workspaces, on }).is_ok() {
            *told = Some(now);
        }
    }
    drop(told);
    static EDGES: Mutex<Option<[bool; 4]>> = Mutex::new(None);
    let now = edges(look);
    let mut told = EDGES.lock().unwrap_or_else(PoisonError::into_inner);
    if *told != Some(now) && ours.ask(&Ask::Edges { on: now }).is_ok() {
        *told = Some(now);
    }
    drop(told);
    let swiped = chosen.get(SWIPED.swap(NONE, Ordering::AcqRel));
    let drawn = EDGE.swap(NONE, Ordering::AcqRel);
    // A taskbar that has hidden itself comes back before Start opens.
    if drawn == BOTTOM && bar_hide::hidden() {
        bar_hide::summon();
        // The taskbar may have been drawn already.
        crate::native::wake();
        return None;
    }
    let starts = swiped
        .copied()
        .or_else(|| from_edges(look).get(drawn).copied());
    Some(starts?.0?.action.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_edge_has_its_choice() {
        let look = Appearance::default();
        let ids = from_edges(&look).map(|starts| starts.0.map(|command| command.id));
        assert_eq!(
            ids,
            [
                Some("overview"),
                Some("notifications"),
                Some("quick"),
                Some("start")
            ]
        );
        assert_eq!(edge(Side::Left, true), Some(0));
        assert_eq!(edge(Side::Right, false), Some(1));
        assert_eq!(edge(Side::Right, true), Some(2));
        assert_eq!(edge(Side::Bottom, true), Some(BOTTOM));
        assert_eq!(edge(Side::Top, false), None);
    }

    #[test]
    fn an_edge_with_nothing_stays_with_the_app() {
        let mut look = Appearance::default();
        assert_eq!(edges(&look), [true; 4]);
        look.edge_left = Starts::NOTHING;
        look.edge_right_up = Starts::NOTHING;
        look.edge_bottom = Starts::NOTHING;
        look.edge_top = false;
        // The lower half still has something.
        assert_eq!(edges(&look), [false, true, false, false]);
        look.hide_bar = HideBar::Always;
        assert!(edges(&look)[2], "a hidden taskbar has to come back");
    }
}
