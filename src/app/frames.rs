//! Counts the pictures and notes once in a while what asked for them, so that
//! nothing draws all the time unnoticed. A finished build does it when asked.
use eframe::egui::Context;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

const USUAL: Duration = Duration::from_secs(60);

pub(crate) struct Frames {
    on: bool,
    since: Instant,
    every: Duration,
    drawn: u32,
    causes: HashMap<String, u32>,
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
        }
    }

    pub fn count(&mut self, ctx: &Context, name: &str) {
        if !self.on {
            return;
        }
        self.drawn += 1;
        for cause in ctx.repaint_causes() {
            *self.causes.entry(cause.to_string()).or_default() += 1;
        }
        let passed = self.since.elapsed();
        if passed >= self.every {
            crate::log(&line(name, self.drawn, passed, &self.causes));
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
    fn the_most_frequent_cause_comes_first() {
        let causes = [("clock.rs:3", 2), ("draw.rs:9", 40), ("bar.rs:1", 2)];
        let causes = causes.map(|(at, times)| (at.to_owned(), times)).into();
        assert_eq!(
            line("Bar", 44, Duration::from_secs(60), &causes),
            "Bar: 44 pictures in 60 seconds. 40 by draw.rs:9, 2 by bar.rs:1, 2 by clock.rs:3"
        );
    }
}
