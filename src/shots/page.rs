//! A page that is longer than its window. It is scrolled bit by bit, and the
//! pictures of it are joined where they show the same rows.

#[path = "page/join.rs"]
mod join;

use super::{
    native::{self, Scene, Scroller},
    picture::Picture,
};
use crate::record::Area as Units;
use join::{Joiner, Step};
use std::{
    thread,
    time::{Duration, Instant},
};

/// Time for our own window to leave, and for another one to come to the front.
const LEAVE: Duration = Duration::from_millis(300);
const LOOK: Duration = Duration::from_millis(60);
/// Something always moves on some pages, so it is not waited for longer.
const STILL: Duration = Duration::from_millis(1200);
/// A page may still be loading what comes next.
const LOADING: Duration = Duration::from_millis(900);
const MOST_STEPS: usize = 200;

/// Takes the picture of the page in this window or part of it. Moving the mouse
/// ends it early. The sentence says why a page is not complete.
pub fn take(
    scene: &Scene,
    window: Option<isize>,
    area: Units,
) -> Result<(Picture, Option<&'static str>), String> {
    let window = window.or_else(|| scene.window_at(area));
    thread::sleep(LEAVE);
    if let Some(window) = window {
        native::bring(window);
        thread::sleep(LEAVE);
    }
    let first = native::area(area)?;
    let mut joiner = Joiner::new(first.clone());
    let scroller = Scroller::start([(area[0] + area[2]) / 2, (area[1] + area[3]) / 2])?;
    let mut said = None;
    let mut clicks = 1;
    let mut now = first;
    let mut waited = false;
    for _ in 0..MOST_STEPS {
        scroller.down(clicks)?;
        now = still(area, &now)?;
        if scroller.disturbed() {
            said = Some("The mouse was moved, so the picture ends here.");
            break;
        }
        match joiner.add(&now) {
            Step::Joined(rows) => {
                waited = false;
                clicks = joiner.clicks(rows);
            }
            Step::Same if waited => break,
            Step::Same => {
                waited = true;
                thread::sleep(LOADING);
            }
            Step::Lost => {
                said = Some("The rest of the page changed while it was scrolled.");
                break;
            }
            Step::Full => {
                said = Some("The page is very long. This is the first part.");
                break;
            }
        }
    }
    drop(scroller);
    if native::locked() {
        return Err(native::LOCKED.into());
    }
    Ok((joiner.finish(), said))
}

/// The next picture, once two in a row are the same.
fn still(area: Units, before: &Picture) -> Result<Picture, String> {
    let start = Instant::now();
    thread::sleep(LOOK);
    let mut last = native::area(area)?;
    // An app needs a moment before anything moves.
    let answers = Duration::from_millis(250);
    loop {
        thread::sleep(LOOK);
        let next = native::area(area)?;
        let waits = next == *before && start.elapsed() < answers;
        if (next == last && !waits) || start.elapsed() > STILL {
            return Ok(next);
        }
        last = next;
    }
}
