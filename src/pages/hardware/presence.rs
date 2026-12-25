//! Whether a page's device or service is here, asked without holding up a frame.
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Devices come and go, so an old answer is asked for again.
const OLD: Duration = Duration::from_secs(3);

pub struct Presence {
    found: AtomicBool,
    looked: Mutex<Option<Instant>>,
}

impl Presence {
    pub const fn new() -> Self {
        Self {
            found: AtomicBool::new(false),
            looked: Mutex::new(None),
        }
    }

    /// The last answer, which is no until the first one is in.
    pub fn get(&'static self, look: fn() -> bool) -> bool {
        let mut looked = self.looked.lock().unwrap_or_else(|held| held.into_inner());
        if !cfg!(test) && looked.is_none_or(|at| at.elapsed() > OLD) {
            *looked = Some(Instant::now());
            std::thread::spawn(move || {
                let found = look();
                if self.found.swap(found, Ordering::Relaxed) != found {
                    crate::native::wake();
                }
            });
        }
        self.found.load(Ordering::Relaxed)
    }
}
