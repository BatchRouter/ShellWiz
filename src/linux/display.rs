//! Display modes.
use super::Mode;
#[cfg(test)]
use super::Resolution;

/// The complete mode the system reported, kept to restore it exactly.
pub(super) type NativeMode = ModeState;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Target {
    pub device: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Screen {
    pub device: String,
    pub primary: bool,
    active: ModeState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ModeState {
    pub mode: Mode,
}

impl ModeState {
    pub fn with_mode(self, mode: Mode) -> Self {
        Self { mode }
    }
}

impl Screen {
    pub fn target(&self) -> Option<Target> {
        Some(Target {
            device: self.device.clone(),
        })
    }
    pub fn active(&self) -> ModeState {
        self.active
    }
    pub fn label(&self) -> String {
        self.device.clone()
    }
    pub fn same_outputs(&self, other: &Self) -> bool {
        self.device == other.device && self.primary == other.primary
    }
}

pub(super) fn snapshot() -> Result<Vec<Screen>, String> {
    Err("Changing display modes is not available on Linux yet.".into())
}

pub(super) fn supported_modes(_target: &Target, _active: ModeState) -> Vec<Mode> {
    Vec::new()
}

pub(super) fn supported_mode(
    _target: &Target,
    _active: ModeState,
    _requested: Mode,
) -> Result<NativeMode, String> {
    Err("The display no longer lists this mode.".into())
}

pub(super) fn saved_mode(target: &Target) -> Result<ModeState, String> {
    current_mode(target)
}

pub(super) fn current_mode(_target: &Target) -> Result<NativeMode, String> {
    Err("The display is not available.".into())
}

pub(super) fn state(mode: &NativeMode) -> ModeState {
    *mode
}

#[cfg(test)]
pub(super) fn fixture(width: u32) -> NativeMode {
    ModeState {
        mode: Mode {
            resolution: Resolution {
                width,
                height: 1080,
            },
            hz: 60,
        },
    }
}

pub(super) enum Change {
    Test,
    Preview,
    Keep,
    Restore,
}

pub(super) fn set_mode(_target: &Target, _mode: NativeMode, _change: Change) -> Result<(), String> {
    Err("Changing display modes is not available on Linux yet.".into())
}
