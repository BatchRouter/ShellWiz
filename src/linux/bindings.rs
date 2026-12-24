//! Global shortcuts chosen in KeyWiz.
use shellwiz::keywiz::Action;

pub fn pending() -> Option<Action> {
    None
}

pub struct Runtime {
    pub start: String,
}

impl Runtime {
    pub fn new(_window: isize, _shared: bool) -> Self {
        Self {
            start: String::new(),
        }
    }
    pub fn background_enabled(&self) -> bool {
        false
    }
    pub fn poll(&mut self) -> Option<String> {
        None
    }
}
