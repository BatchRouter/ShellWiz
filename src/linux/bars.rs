//! Taskbars on the available displays. Only the primary display has one for now.
use crate::{
    displays::{self, Display},
    native,
};
use std::time::{Duration, Instant};

const REFRESH: Duration = Duration::from_secs(1);
pub const EXIT: usize = 7;
pub const SHOW_DESKTOP: usize = 8;
pub const STANDALONE_FLAG: &str = "--standalone-bar";
pub const OVERLAY_FLAG: &str = "--overlay";

pub struct Bars {
    next: Instant,
}

fn primary() -> Option<Display> {
    displays::all()
        .ok()?
        .into_iter()
        .find(|display| display.primary)
}

impl Bars {
    pub fn new(
        _helper: bool,
        _standalone: bool,
        _verify: bool,
    ) -> Result<(Self, Option<Display>), String> {
        Ok((
            Self {
                next: Instant::now(),
            },
            primary(),
        ))
    }

    /// Sends an action to the main taskbar. False when this is the main one.
    pub fn forward(&self, _action: usize) -> bool {
        false
    }

    /// Follows display changes. False ends this taskbar.
    pub fn poll(&mut self, host: &mut native::Host) -> bool {
        let now = Instant::now();
        if now >= self.next {
            self.next = now + REFRESH;
            // A display can be missing for a moment after sleep. Keep the bar.
            if let Some(display) = primary() {
                host.set_display(display);
            }
        }
        true
    }
}
