//! Power mode, screen and sleep timers.
#[derive(Clone, Copy)]
pub(super) enum Source {
    PluggedIn,
    Battery,
}

#[derive(Clone, Copy)]
pub(super) enum Timeout {
    Screen,
    Sleep,
}

pub(super) struct Plan {
    pub(super) name: Option<String>,
}

impl Plan {
    pub(super) fn read() -> Result<Self, String> {
        Err("Power settings are not available on Linux yet.".into())
    }
    pub(super) fn require_active(&self) -> Result<(), String> {
        Ok(())
    }
    pub(super) fn read_timeout(&self, _source: Source, _timeout: Timeout) -> Result<u32, String> {
        Err("Not available on Linux yet.".into())
    }
    pub(super) fn set_timeout(
        &self,
        _source: Source,
        _timeout: Timeout,
        _before: u32,
        _after: u32,
    ) -> Result<(), String> {
        Err("Not available on Linux yet.".into())
    }
}

pub(super) fn has_battery() -> bool {
    false
}

pub(super) fn read_mode(_source: Source) -> Result<u32, String> {
    Err("Not available on Linux yet.".into())
}

pub(super) fn write_mode(_source: Source, _value: u32) -> Result<(), String> {
    Err("Not available on Linux yet.".into())
}
