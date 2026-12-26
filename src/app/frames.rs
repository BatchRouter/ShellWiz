//! Counts the pictures and notes once in a while what asked for them, so that
//! nothing draws all the time unnoticed. While something moves it also looks
//! how long each picture let people wait. A finished build does it when asked.
use eframe::egui::Context;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

const USUAL: Duration = Duration::from_secs(60);
/// One and a half pictures of a display that shows 60 a second.
const LATE: Duration = Duration::from_millis(25);
/// After a longer wait something new woke the window, such as the clock.
const PAUSE: Duration = Duration::from_millis(400);

pub(crate) struct Frames {
    on: bool,
    since: Instant,
    every: Duration,
    drawn: u32,
    causes: HashMap<String, u32>,
    before: Option<Instant>,
    motion: Motion,
    /// Whether somebody asked for the numbers of this run.
    asked: bool,
    /// When the key came that opened the panel in this picture.
    key: Option<Instant>,
}

/// The pictures that had to come at once because something moved.
#[derive(Default)]
struct Motion {
    /// How many in a row had to come at once.
    row: u32,
    pictures: u32,
    late: u32,
    longest: Duration,
}

impl Motion {
    fn add(&mut self, at_once: bool, waited: Duration) {
        let moves = at_once && waited < PAUSE;
        self.row = if moves { self.row + 1 } else { 0 };
        // Any news is drawn twice at once. Only more than that is a movement.
        if self.row <= 2 {
            return;
        }
        self.pictures += 1;
        self.late += u32::from(waited > LATE);
        self.longest = self.longest.max(waited);
    }

    fn line(&self) -> String {
        if self.pictures == 0 {
            return String::new();
        }
        format!(
            ". Moving: {} pictures, {} late, longest wait {} ms",
            self.pictures,
            self.late,
            self.longest.as_millis()
        )
    }
}

impl Frames {
    pub fn new() -> Self {
        let seconds = std::env::var("SHELLWIZ_FRAMES").ok();
        let seconds = seconds.and_then(|text| text.parse().ok());
        Self {
            on: cfg!(debug_assertions) || seconds.is_some(),
            since: Instant::now(),
            every: seconds.map_or(USUAL, Duration::from_secs),
            drawn: 0,
            causes: HashMap::new(),
            before: None,
            motion: Motion::default(),
            asked: seconds.is_some(),
            key: None,
        }
    }

    /// The next picture says how long this one took from the key.
    pub fn opened_by(&mut self, key: Option<Instant>) {
        self.key = key.filter(|_| self.asked);
    }

    pub fn count(&mut self, ctx: &Context, name: &str) {
        if !self.on {
            return;
        }
        if let Some(key) = self.key.take() {
            let passed = key.elapsed().as_millis();
            crate::log(&format!(
                "{name}: a panel was drawn {passed} ms after its key"
            ));
        }
        self.drawn += 1;
        let now = Instant::now();
        let before = self.before.replace(now);
        if let Some(before) = before {
            let at_once = ctx.requested_repaint_last_pass();
            self.motion.add(at_once, now - before);
        }
        for cause in ctx.repaint_causes() {
            *self.causes.entry(cause.to_string()).or_default() += 1;
        }
        let passed = self.since.elapsed();
        if passed >= self.every {
            let row = self.motion.row;
            let motion = std::mem::replace(
                &mut self.motion,
                Motion {
                    row,
                    ..Motion::default()
                },
            )
            .line();
            crate::log(&(line(name, self.drawn, passed, &self.causes) + &motion));
            self.since = Instant::now();
            self.drawn = 0;
            self.causes.clear();
        }
    }
}

/// The most frequent causes first.
fn line(name: &str, drawn: u32, passed: Duration, causes: &HashMap<String, u32>) -> String {
    let mut causes: Vec<_> = causes.iter().collect();
    causes.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let causes: Vec<_> = causes
        .iter()
        .take(4)
        .map(|(cause, times)| format!("{times} by {cause}"))
        .collect();
    format!(
        "{name}: {drawn} pictures in {} seconds. {}",
        passed.as_secs(),
        causes.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wait_over_one_and_a_half_pictures_is_late() {
        let mut motion = Motion::default();
        assert_eq!(motion.line(), "");
        for waited in [90, 90, 16, 17, 25, 41] {
            motion.add(true, Duration::from_millis(waited));
        }
        motion.add(false, Duration::from_millis(90));
        motion.add(true, Duration::from_millis(90));
        for _ in 0..4 {
            motion.add(true, Duration::from_secs(1));
        }
        assert_eq!(
            motion.line(),
            ". Moving: 4 pictures, 1 late, longest wait 41 ms"
        );
    }

    #[test]
    fn the_most_frequent_cause_comes_first() {
        let causes = [("clock.rs:3", 2), ("draw.rs:9", 40), ("bar.rs:1", 2)];
        let causes = causes.map(|(at, times)| (at.to_owned(), times)).into();
        assert_eq!(
            line("Bar", 44, Duration::from_secs(60), &causes),
            "Bar: 44 pictures in 60 seconds. 40 by draw.rs:9, 2 by bar.rs:1, 2 by clock.rs:3"
        );
    }
}
