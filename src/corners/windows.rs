//! Looks where the pointer is. A hook would stand in the way of every movement
//! of the mouse, so this asks a few times a second, and more often while the
//! pointer moves.
use super::watch::{Next, Watch, corner};
use crate::{displays, layouts::Bounds};
use std::{
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::POINT,
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON},
        Shell::{
            QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
            SHQueryUserNotificationState,
        },
        WindowsAndMessaging::GetCursorPos,
    },
};

const MOVING: Duration = Duration::from_millis(30);
const RESTING: Duration = Duration::from_millis(100);
/// Displays do not change more often than that.
const DISPLAYS: Duration = Duration::from_secs(2);

type Wanted = ([bool; 4], Duration);
static WANTED: Mutex<Wanted> = Mutex::new(([false; 4], Duration::ZERO));
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn listen(on: [bool; 4], rest: Duration) {
    *WANTED.lock().unwrap_or_else(PoisonError::into_inner) = (on, rest);
    if on.contains(&true) && !RUNNING.swap(true, Ordering::AcqRel) {
        thread::spawn(watch);
    }
}

fn areas() -> Vec<Bounds> {
    let displays = displays::all().unwrap_or_default();
    let areas = displays.into_iter().map(|display| display.bounds);
    areas
        .map(|area| [area.left, area.top, area.right, area.bottom])
        .collect()
}

fn watch() {
    let (mut watch, mut last) = (Watch::default(), None);
    let (mut displays, mut asked) = (areas(), Instant::now());
    loop {
        let (on, rest) = *WANTED.lock().unwrap_or_else(PoisonError::into_inner);
        if !on.contains(&true) {
            RUNNING.store(false, Ordering::Release);
            return;
        }
        let mut point = POINT { x: 0, y: 0 };
        // It says no on the lock screen.
        // SAFETY: the point lives through the call.
        let known = unsafe { GetCursorPos(&mut point) } != 0;
        let place = known.then_some((point.x, point.y));
        let moved = place != last;
        last = place;
        if moved && asked.elapsed() > DISPLAYS {
            (displays, asked) = (areas(), Instant::now());
        }
        let here = place.and_then(|(x, y)| corner(&displays, x.into(), y.into()));
        let here = here.filter(|corner| on[*corner]);
        let next = watch.look(here, held(), rest, Instant::now());
        if let Next::Start(corner) = next {
            super::entered(corner, full_screen());
        }
        let waits = matches!(next, Next::Wait(_));
        thread::sleep(if moved || waits { MOVING } else { RESTING });
    }
}

fn held() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
        .into_iter()
        // SAFETY: it only reads the state of a button.
        .any(|button| unsafe { GetAsyncKeyState(i32::from(button)) } < 0)
}

/// Whether an app fills the screen, such as a film, a game or a talk.
fn full_screen() -> bool {
    let mut state = 0;
    // SAFETY: the number lives through the call.
    let known = unsafe { SHQueryUserNotificationState(&mut state) } >= 0;
    let busy = [
        QUNS_BUSY,
        QUNS_RUNNING_D3D_FULL_SCREEN,
        QUNS_PRESENTATION_MODE,
    ];
    known && busy.contains(&state)
}
