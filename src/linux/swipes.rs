//! What a swipe over the touchpad starts in our own session. The window manager
//! sees the fingers and says which way they went.
use crate::{
    Action,
    commands::Starts,
    model::Appearance,
    wm::ours::{
        self,
        messages::{Ask, SWIPES},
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
    let command = chosen.get(SWIPED.swap(NONE, Ordering::AcqRel))?.0?;
    Some(command.action.clone())
}
