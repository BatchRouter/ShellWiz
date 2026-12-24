//! Mouse, keyboard and accessibility preferences.
#[derive(Clone, Copy)]
pub(super) enum Preference {
    PointerSpeed,
    PrimaryButton,
    DoubleClickTime,
    WheelLines,
    WheelChars,
    SnapToDefault,
    RepeatDelay,
    RepeatRate,
    AccessKeys,
    CaretWidth,
    Animations,
    FontSmoothing,
    NotificationTime,
}

impl Preference {
    pub(super) fn read(self) -> Result<u32, String> {
        Err("Not available on Linux yet.".into())
    }
    pub(super) fn write(self, _value: u32) -> Result<(), String> {
        Err("Not available on Linux yet.".into())
    }
}
