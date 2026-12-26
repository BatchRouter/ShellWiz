//! Days and times as the person writes them.
use windows_sys::Win32::{
    Foundation::SYSTEMTIME,
    Globalization::{DATE_SHORTDATE, GetDateFormatEx},
    System::Time::SystemTimeToTzSpecificLocalTime,
};

pub fn short_date(day: &SYSTEMTIME) -> Option<String> {
    let mut text = [0_u16; 80];
    // SAFETY: the room is as long as said. No name asks for the person's own locale.
    let length = unsafe {
        GetDateFormatEx(
            std::ptr::null(),
            DATE_SHORTDATE,
            day,
            std::ptr::null(),
            text.as_mut_ptr(),
            text.len() as i32,
            std::ptr::null(),
        )
    };
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    Some(String::from_utf16_lossy(&text[..length]))
}

/// A time of the system, which counts in UTC, on the clock of the person.
pub fn local(utc: &SYSTEMTIME) -> Option<SYSTEMTIME> {
    let mut local = SYSTEMTIME::default();
    // SAFETY: no zone asks for the one of this computer.
    let answer = unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), utc, &mut local) };
    (answer != 0).then_some(local)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_written_with_its_year() {
        let day = SYSTEMTIME {
            wYear: 2026,
            wMonth: 3,
            wDay: 1,
            ..Default::default()
        };
        assert!(short_date(&day).is_some_and(|text| text.contains("26")));
        assert!(local(&day).is_some());
    }
}
