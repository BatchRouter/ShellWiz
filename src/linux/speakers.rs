//! Master volume of the default output.
use crate::tray::{Audio, AudioChanges};

pub struct Speakers;

impl Speakers {
    pub fn open() -> Self {
        Self
    }

    /// Applies pending edits and returns the resulting state.
    pub fn sync(&self, _pending: AudioChanges) -> Option<Audio> {
        None
    }
}
