//! Which windows a taskbar leaves to the bar of another display. A thread
//! looks, so that drawing never waits for the display server.
use crate::{
    displays::{self, Display},
    layouts::Bounds,
    native,
    wm::{self, WindowManager},
};
use std::{
    collections::HashSet,
    sync::{
        Mutex, MutexGuard, Once, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const AGAIN: Duration = Duration::from_millis(300);
/// With one display, or when every window shows, there is nothing to follow.
const IDLE: Duration = Duration::from_secs(1);

/// The display of this taskbar. None inside is the primary one.
static BAR: OnceLock<Option<String>> = OnceLock::new();
static ONLY_OWN: AtomicBool = AtomicBool::new(false);
static ELSEWHERE: Mutex<Option<HashSet<isize>>> = Mutex::new(None);

pub fn bar_is_on(display: Option<String>) {
    let _ = BAR.set(display);
}

fn elsewhere_now() -> MutexGuard<'static, Option<HashSet<isize>>> {
    ELSEWHERE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes the choice "only the windows of its display". Without a taskbar of a
/// display, such as in a preview, every window shows.
pub fn follow(only_own: bool) {
    static STARTED: Once = Once::new();
    let Some(bar) = BAR.get() else { return };
    ONLY_OWN.store(only_own, Ordering::Relaxed);
    if only_own {
        STARTED.call_once(|| {
            std::thread::spawn(move || watch(bar.as_deref()));
        });
    }
}

/// Whether this taskbar has a button for the window. A new one shows on every
/// bar for a moment, until its place is known.
pub fn shows(window: isize) -> bool {
    !ONLY_OWN.load(Ordering::Relaxed)
        || elsewhere_now()
            .as_ref()
            .is_none_or(|others| !others.contains(&window))
}

fn watch(bar: Option<&str>) {
    loop {
        let all = match ONLY_OWN.load(Ordering::Relaxed) {
            true => displays::all().unwrap_or_default(),
            false => Vec::new(),
        };
        if let Some(found) = look(&all, bar) {
            let changed = elsewhere_now().as_ref() != Some(&found);
            if changed {
                *elsewhere_now() = Some(found);
                native::wake();
            }
        }
        std::thread::sleep(if all.len() < 2 { IDLE } else { AGAIN });
    }
}

/// `None` when the display of the bar is not there.
fn look(all: &[Display], bar: Option<&str>) -> Option<HashSet<isize>> {
    let own = all.iter().find(|display| match bar {
        Some(name) => display.device == name,
        None => display.primary,
    })?;
    let edges = |r: crate::native::RECT| [r.left, r.top, r.right, r.bottom];
    let screens: Vec<Bounds> = all.iter().map(|display| edges(display.bounds)).collect();
    // With one display there is nothing to ask the windows.
    if screens.len() < 2 {
        return Some(HashSet::new());
    }
    let windows = wm::get().stack().into_iter();
    let placed = windows.filter_map(|id| Some((id, area(id)?)));
    Some(elsewhere(&screens, edges(own.bounds), placed))
}

fn area(window: isize) -> Option<Bounds> {
    match wm::ours::get() {
        Some(ours) => ours.place_of(window).map(|place| place.area),
        None => wm::x11::server()?.geometry(window),
    }
}

/// The windows that are on another screen than `own`.
fn elsewhere(
    screens: &[Bounds],
    own: Bounds,
    windows: impl Iterator<Item = (isize, Bounds)>,
) -> HashSet<isize> {
    windows
        .filter(|(_, area)| wm::nearest(screens, *area).is_some_and(|screen| screen != own))
        .map(|(id, _)| id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_belongs_to_the_screen_under_its_middle() {
        let left = [0, 0, 1000, 800];
        let right = [1000, 0, 2000, 800];
        let windows = [
            (1, [100, 100, 500, 400]),
            (2, [900, 100, 1500, 400]),
            // Off every screen: the closest one.
            (3, [3000, 0, 3200, 200]),
        ];
        let found = |screens: &[Bounds], own| elsewhere(screens, own, windows.into_iter());
        assert_eq!(found(&[left, right], left), HashSet::from([2, 3]));
        assert_eq!(found(&[left, right], right), HashSet::from([1]));
        // The other display was unplugged.
        assert_eq!(found(&[left], left), HashSet::new());
    }
}
