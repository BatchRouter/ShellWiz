use std::{io, ptr::null_mut};

use windows_sys::Win32::Foundation::{GetLastError, SetLastError};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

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

#[derive(Clone, Copy)]
enum Input {
    Number,
    UiFlag,
    Value,
    ValueFlag,
}

impl Preference {
    fn actions(
        self,
    ) -> (
        SYSTEM_PARAMETERS_INFO_ACTION,
        SYSTEM_PARAMETERS_INFO_ACTION,
        Input,
    ) {
        use Input::*;
        match self {
            Self::PointerSpeed => (SPI_GETMOUSESPEED, SPI_SETMOUSESPEED, Value),
            Self::PrimaryButton => (0, SPI_SETMOUSEBUTTONSWAP, UiFlag),
            Self::DoubleClickTime => (0, SPI_SETDOUBLECLICKTIME, Number),
            Self::WheelLines => (SPI_GETWHEELSCROLLLINES, SPI_SETWHEELSCROLLLINES, Number),
            Self::WheelChars => (SPI_GETWHEELSCROLLCHARS, SPI_SETWHEELSCROLLCHARS, Number),
            Self::SnapToDefault => (SPI_GETSNAPTODEFBUTTON, SPI_SETSNAPTODEFBUTTON, UiFlag),
            Self::RepeatDelay => (SPI_GETKEYBOARDDELAY, SPI_SETKEYBOARDDELAY, Number),
            Self::RepeatRate => (SPI_GETKEYBOARDSPEED, SPI_SETKEYBOARDSPEED, Number),
            Self::AccessKeys => (SPI_GETKEYBOARDCUES, SPI_SETKEYBOARDCUES, ValueFlag),
            Self::CaretWidth => (SPI_GETCARETWIDTH, SPI_SETCARETWIDTH, Value),
            Self::Animations => (
                SPI_GETCLIENTAREAANIMATION,
                SPI_SETCLIENTAREAANIMATION,
                ValueFlag,
            ),
            Self::FontSmoothing => (SPI_GETFONTSMOOTHING, SPI_SETFONTSMOOTHING, UiFlag),
            Self::NotificationTime => (SPI_GETMESSAGEDURATION, SPI_SETMESSAGEDURATION, Value),
        }
    }

    pub(super) fn read(self) -> Result<u32, String> {
        match self {
            Self::PrimaryButton => {
                return Ok(u32::from(unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0));
            }
            Self::DoubleClickTime => return Ok(unsafe { GetDoubleClickTime() }),
            _ => {}
        }
        let (get, _, input) = self.actions();
        let mut value = 0u32;
        // The SPI getters used here write one 32-bit UINT, DWORD, int or BOOL.
        unsafe {
            SetLastError(0);
            if SystemParametersInfoW(get, 0, (&raw mut value).cast(), 0) == 0 {
                return Err(last_error());
            }
        }
        Ok(match input {
            Input::UiFlag | Input::ValueFlag => u32::from(value != 0),
            _ => value,
        })
    }

    pub(super) fn write(self, value: u32) -> Result<(), String> {
        let (_, set, input) = self.actions();
        // These setters take a scalar in either uiParam or pvParam, as specified
        // for the individual SPI action. pvParam here is an integer-sized value.
        let (ui_param, param) = match input {
            Input::Number | Input::UiFlag => (value, null_mut()),
            Input::Value | Input::ValueFlag => (0, value as usize as *mut _),
        };
        unsafe {
            SetLastError(0);
            if SystemParametersInfoW(set, ui_param, param, SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)
                == 0
            {
                return Err(last_error());
            }
        }
        Ok(())
    }
}

fn last_error() -> String {
    let code = unsafe { GetLastError() };
    if code == 0 {
        "Windows did not provide an error code.".into()
    } else {
        io::Error::from_raw_os_error(code as i32).to_string()
    }
}
