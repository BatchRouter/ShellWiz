//! Outputs and per-app volume.
use super::{Changes, OutputView, Snapshot, Target};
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

    pub(super) fn snapshot(&self, _view: &OutputView) -> Snapshot {
        Snapshot {
            unavailable: true,
            ..Snapshot::default()
        }
    }

    pub(super) fn apply(&self, _view: &OutputView, _edits: &HashMap<Target, Changes>) -> bool {
        false
    }
}
