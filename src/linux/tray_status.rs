//! Volume, network and battery state for the taskbar.
use super::{Battery, Network};
pub(super) use speakers::Speakers;

#[path = "speakers.rs"]
mod speakers;
#[path = "tray_network.rs"]
mod tray_network;

pub(super) fn network() -> Network {
    tray_network::network()
}

pub(super) fn battery() -> Option<Battery> {
    None
}
