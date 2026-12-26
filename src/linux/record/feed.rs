//! Our own window manager gives one picture at a time, when asked. They are
//! written into the program that records, at the pace that it expects.

use super::{frame::Frame, recorder::Event};
use crate::{
    record::{Area, RATE, Target, Why},
    wm::ours,
};
use std::{
    io::Write,
    process::ChildStdin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
    thread,
    time::{Duration, Instant},
};

/// Pictures that may fail in a row before it counts as broken.
const PATIENCE: u32 = 20;

pub struct Feed {
    pub target: Target,
    pub pointer: bool,
    pub size: [usize; 2],
    pub first: Vec<u8>,
    pub over: Arc<AtomicBool>,
    pub say: Sender<Event>,
    pub frame: Option<Frame>,
}

/// A window is followed while it moves; its size stays what it was.
fn follow(target: Target) -> Option<Area> {
    let Target::Window { id, area } = target else {
        return Some(target.area());
    };
    let desk = ours::get()?.desk();
    let window = desk
        .windows
        .iter()
        .find(|window| window.id as isize == id)?;
    let [left, top, ..] = window.area;
    Some([left, top, left + area[2] - area[0], top + area[3] - area[1]])
}

/// How many pictures there have to be by now.
fn due(passed: Duration) -> u64 {
    (passed.as_secs_f64() * f64::from(RATE)) as u64 + 1
}

impl Feed {
    pub fn run(mut self, mut input: ChildStdin) {
        let Some(ours) = ours::get() else { return };
        let began = Instant::now();
        let mut picture = std::mem::take(&mut self.first);
        let (mut written, mut fresh, mut failed) = (0_u64, 1_u64, 0);
        let mut place = self.target.area();
        let why = loop {
            if self.over.load(Ordering::Acquire) {
                break None;
            }
            // A late picture is written again, so that the time stays right.
            while written < due(began.elapsed()) {
                if input.write_all(&picture).is_err() {
                    break;
                }
                written += 1;
            }
            let next = Duration::from_secs_f64(written as f64 / f64::from(RATE));
            thread::sleep(next.saturating_sub(began.elapsed()));
            if ours.desk().locked {
                break Some(Why::Locked);
            }
            let Some(area) = follow(self.target) else {
                break Some(Why::Window);
            };
            if area != place {
                place = area;
                if let Some(frame) = &self.frame {
                    frame.put(area);
                }
            }
            match ours.picture(area, self.pointer) {
                Ok((size, next)) if size == self.size => {
                    picture = next;
                    fresh += 1;
                    failed = 0;
                }
                Ok(_) => break Some(Why::Screen),
                Err(_) if failed < PATIENCE => failed += 1,
                Err(_) => break Some(Why::Failed),
            }
        };
        let seconds = began.elapsed().as_secs_f64();
        crate::log(&format!(
            "Recorded {written} pictures in {seconds:.1} s, {fresh} of them new."
        ));
        if let Some(why) = why {
            let _ = self.say.send(Event::Stop(why));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pace_follows_the_clock() {
        assert_eq!(due(Duration::ZERO), 1);
        assert_eq!(due(Duration::from_secs(2)), u64::from(RATE) * 2 + 1);
    }
}
