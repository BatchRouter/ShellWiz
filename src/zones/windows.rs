//! Time zones from the ICU library that is part of Windows.

use std::ffi::CStr;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Globalization::{
    UCAL_DST_OFFSET, UCAL_GREGORIAN, UCAL_ZONE_OFFSET, ucal_close, ucal_get, ucal_open,
    ucal_openTimeZones, ucal_setMillis, uenum_close, uenum_next,
};

/// All zones by name, such as `Asia/Tokyo`.
pub fn names() -> Vec<String> {
    let mut status = 0;
    let mut names = Vec::new();
    let list = unsafe { ucal_openTimeZones(&mut status) };
    if list.is_null() {
        return names;
    }
    loop {
        let name = unsafe { uenum_next(list, null_mut(), &mut status) };
        // Above zero is an error, below zero a remark.
        if name.is_null() || status > 0 {
            break;
        }
        let name = unsafe { CStr::from_ptr(name.cast()) };
        names.push(name.to_string_lossy().into_owned());
    }
    unsafe { uenum_close(list) };
    names
}

/// Seconds to add to UTC at that moment, or for `None` where this computer is.
pub fn offset(zone: Option<&str>, utc: i64) -> Option<i64> {
    let name: Vec<u16> = zone.unwrap_or_default().encode_utf16().collect();
    let start = if zone.is_some() {
        name.as_ptr()
    } else {
        null()
    };
    let mut status = 0;
    let locale = c"en".as_ptr().cast();
    let calendar = unsafe {
        ucal_open(
            start,
            name.len() as i32,
            locale,
            UCAL_GREGORIAN,
            &mut status,
        )
    };
    if calendar.is_null() {
        return None;
    }
    let mut total = 0;
    unsafe {
        ucal_setMillis(calendar, utc as f64 * 1000.0, &mut status);
        for part in [UCAL_ZONE_OFFSET, UCAL_DST_OFFSET] {
            total += i64::from(ucal_get(calendar.cast_const().cast(), part, &mut status));
        }
        ucal_close(calendar);
    }
    (status <= 0).then_some(total / 1000)
}
