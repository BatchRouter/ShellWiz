//! What happens when the pointer goes into a corner of the screen. The person
//! chooses it from the list in `commands.rs`.
#[cfg(target_os = "linux")]
#[path = "linux/corners.rs"]
mod native;
#[cfg(windows)]
#[path = "corners/windows.rs"]
mod native;
mod watch;

use crate::{
    Action,
    commands::{Command, Starts},
    model::{Appearance, CornerWait},
};
use eframe::egui::Context;
use std::{
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

const NONE: usize = usize::MAX;
/// Added to a corner while an app fills the screen.
const FULL: usize = 4;
static ENTERED: AtomicUsize = AtomicUsize::new(NONE);
static CONTEXT: OnceLock<Context> = OnceLock::new();

/// The part of the system that watches the pointer calls this, and says
/// whether an app fills the screen, such as a film or a game.
pub fn entered(corner: usize, full_screen: bool) {
    ENTERED.store(corner + usize::from(full_screen) * FULL, Ordering::Release);
    if let Some(ctx) = CONTEXT.get() {
        ctx.request_repaint();
    }
}

/// What the corners start: left and right at the top, then at the bottom.
pub fn chosen(look: &Appearance) -> [Starts; 4] {
    [
        look.corner_top_left,
        look.corner_top_right,
        look.corner_bottom_left,
        look.corner_bottom_right,
    ]
}

/// Watches the corners that do something. Returns what one of them asks for.
/// It costs next to nothing, so the taskbar asks in every frame.
pub fn follow(ctx: &Context, look: &Appearance) -> Option<Action> {
    CONTEXT.get_or_init(|| ctx.clone());
    let chosen = chosen(look);
    let rest = match look.corner_wait {
        CornerWait::None => 0,
        CornerWait::Short => 250,
        CornerWait::Long => 700,
    };
    let on = chosen.map(|starts| starts.0.is_some());
    native::listen(on, Duration::from_millis(rest));
    let entered = ENTERED.swap(NONE, Ordering::AcqRel);
    let command = asked(&chosen, entered, look.corners_full_screen)?;
    Some(command.action.clone())
}

fn asked(chosen: &[Starts; 4], entered: usize, over_full_screen: bool) -> Option<&'static Command> {
    let corner = if over_full_screen && entered >= FULL {
        entered.checked_sub(FULL)?
    } else {
        entered
    };
    chosen.get(corner)?.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_screen_apps_are_left_alone() {
        let (start, none) = (Starts::named("start"), Starts::NOTHING);
        let chosen = [start, none, none, start];
        let does = |entered, over| asked(&chosen, entered, over).is_some();
        assert!(does(0, false) && does(3, true));
        assert!(!does(1, false) && !does(NONE, false) && !does(NONE, true));
        assert!(!does(FULL, false) && !does(3 + FULL, false));
        assert!(does(FULL, true) && does(3 + FULL, true) && !does(2 + FULL, true));
    }
}
