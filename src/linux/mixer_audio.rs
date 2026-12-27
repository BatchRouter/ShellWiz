//! Outputs and per-app volume.
use super::{Changes, DeviceMix, Level, Output, OutputView, Session, Snapshot, Target};
use crate::sound::{self, Control, Sink, State, Volume};
use std::collections::HashMap;

type Result<T> = std::result::Result<T, String>;

pub(super) struct Apartment;

impl Apartment {
    pub(super) fn enter() -> Result<Self> {
        Ok(Self)
    }
}

pub(super) struct Backend;

impl Backend {
    pub(super) fn new() -> Result<Self> {
        Ok(Self)
    }

    pub(super) fn snapshot(&self, view: &OutputView) -> Snapshot {
        match sound::read() {
            Ok(state) => snapshot(&state, view),
            Err(_) => Snapshot {
                unavailable: true,
                ..Snapshot::default()
            },
        }
    }

    pub(super) fn apply(&self, view: &OutputView, edits: &HashMap<Target, Changes>) -> bool {
        let Ok(state) = sound::read() else {
            return false;
        };
        let Some(sink) = viewed(&state, view) else {
            return false;
        };
        let mut succeeded = true;
        for (target, changes) in edits {
            // A changed default never inherits an edit made for the old output.
            succeeded &= target.endpoint == sink.name && apply_one(&state, sink, target, *changes);
        }
        succeeded
    }
}

fn viewed<'a>(state: &'a State, view: &OutputView) -> Option<&'a Sink> {
    match view {
        OutputView::Default => state.default_sink(),
        OutputView::Device(name) => state.sink(name),
    }
}

fn apply_one(state: &State, sink: &Sink, target: &Target, changes: Changes) -> bool {
    let (control, volume) = match &target.session_instance {
        None => (Control::Output(&sink.name), &sink.volume),
        Some(id) => {
            let Some(stream) = state
                .streams_on(sink)
                .and_then(|mut streams| streams.find(|stream| stream.index.to_string() == *id))
            else {
                return false;
            };
            (Control::App(stream.index), &stream.volume)
        }
    };
    sound::change(
        control,
        volume,
        changes.volume.map(|(value, _)| value),
        changes.mute.map(|(value, _)| value),
    )
}

fn level(volume: &Volume) -> Level {
    Level {
        volume: volume.percent(),
        muted: volume.muted,
    }
}

fn snapshot(state: &State, view: &OutputView) -> Snapshot {
    let mut outputs: Vec<_> = state
        .sinks
        .iter()
        .map(|sink| Output {
            id: sink.name.clone(),
            name: sink.label.clone(),
        })
        .collect();
    outputs.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
    let mix = viewed(state, view).map(|sink| DeviceMix {
        id: sink.name.clone(),
        master: Some(level(&sink.volume)),
        sessions: state.streams_on(sink).map(|streams| {
            let mut sessions: Vec<_> = streams
                .map(|stream| Session {
                    id: stream.index.to_string(),
                    name: stream.name.clone(),
                    level: level(&stream.volume),
                })
                .collect();
            sessions.sort_by(|left, right| left.name.cmp(&right.name).then(left.id.cmp(&right.id)));
            sessions
        }),
    });
    Snapshot {
        default_id: state.default_sink().map(|sink| sink.name.clone()),
        outputs,
        mix,
        ..Snapshot::default()
    }
}
