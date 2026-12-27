//! This system has a night light of its own, and nothing here changes colors.
use crate::night::Night;
use std::time::Duration;

pub fn available() -> bool {
    false
}

pub fn place() -> Option<(f64, f64)> {
    None
}

pub fn unable() -> Option<&'static str> {
    None
}

pub fn restore() {}

#[derive(Default)]
pub struct Displays {}

impl Displays {
    pub fn apply(&mut self, _: &Night, _: i64, _: bool) -> Option<Duration> {
        None
    }

    pub fn unable(&self) -> Option<&'static str> {
        None
    }
}
