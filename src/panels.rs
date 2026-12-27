//! What the quick panel holds besides its own network and volume cards.
// Only the Linux files make most of these values.
#![cfg_attr(windows, allow(dead_code))]

pub mod battery;
pub mod players;
pub mod tiles;

/// The power modes: the system's name and ours.
pub const MODES: [(&str, &str); 3] = [
    ("power-saver", "Power saver"),
    ("balanced", "Balanced"),
    ("performance", "Performance"),
];
