//! Volume, network and battery state for the taskbar.
use super::{Battery, Network};
pub(super) use speakers::Speakers;

#[path = "speakers.rs"]
mod speakers;

pub(super) fn network() -> Network {
    Network::Unknown
}

pub(super) fn battery() -> Option<Battery> {
    None
}
