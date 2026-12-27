//! Master volume of the default output.
use crate::sound::{self, Control};
use crate::tray::{Audio, AudioChanges};

pub struct Speakers;

impl Speakers {
    pub fn open() -> Self {
        Self
    }

    /// Applies pending edits and returns the resulting state.
    pub fn sync(&self, pending: AudioChanges) -> Option<Audio> {
        let mut state = sound::read().ok()?;
        if pending.volume.is_some() || pending.mute.is_some() {
            let sink = state.default_sink()?;
            sound::change(
                Control::Output(&sink.name),
                &sink.volume,
                pending.volume,
                pending.mute,
            );
            state = sound::read().ok()?;
        }
        let volume = &state.default_sink()?.volume;
        Some(Audio {
            volume: volume.percent(),
            muted: volume.muted,
        })
    }
}
