//! Super and a number, between the thread that hears the keys and the taskbar.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Nothing is 0, and the first app of the bar is 1.
static ASKED: AtomicUsize = AtomicUsize::new(0);
static SHOWN: AtomicBool = AtomicBool::new(false);

/// The place of the app that was asked for, counted from 0.
pub fn take() -> Option<usize> {
    ASKED.swap(0, Ordering::AcqRel).checked_sub(1)
}

/// Whether the apps show their numbers.
pub fn shown() -> bool {
    SHOWN.load(Ordering::Relaxed)
}

#[cfg(target_os = "linux")]
pub fn ask(place: usize) {
    ASKED.store(place + 1, Ordering::Release);
}

/// True when that changes something.
#[cfg(target_os = "linux")]
pub fn show(numbers: bool) -> bool {
    SHOWN.swap(numbers, Ordering::Relaxed) != numbers
}
