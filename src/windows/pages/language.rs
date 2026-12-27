//! Display language, region and formats. Windows has no documented way for a
//! program to change the display language, so changing stays in its page.
use crate::registry::wide;
use windows_sys::Win32::{
    Foundation::SYSTEMTIME, Globalization::*, System::SystemInformation::GetLocalTime,
};

/// The choosers are not offered here.
pub const CHANGES: bool = false;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Locale {
    /// Such as `sv-SE`.
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub language: String,
    pub formats: String,
    pub times: String,
}

impl Choice {
    pub fn set_formats(&mut self, formats: String) {
        self.formats = formats;
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub date: String,
    pub number: String,
    pub money: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub locales: Vec<Locale>,
    pub mine: Choice,
    pub system: Option<Choice>,
    pub preview: Option<Preview>,
    /// The country or region, which Windows keeps apart from the formats.
    pub region: Option<String>,
}

/// The text a call writes with its zero at the end.
fn text(ask: impl Fn(*mut u16, i32) -> i32) -> Option<String> {
    let mut room = [0_u16; 256];
    let length = ask(room.as_mut_ptr(), room.len() as i32);
    let length = usize::try_from(length).ok()?.checked_sub(1)?;
    Some(String::from_utf16_lossy(&room[..length.min(room.len())]))
}

/// The display languages of the person, the used one first.
fn languages() -> Vec<String> {
    let mut room = [0_u16; 1024];
    let (mut count, mut length) = (0, room.len() as u32);
    // SAFETY: the room is as long as said.
    let answer = unsafe {
        GetUserPreferredUILanguages(
            MUI_LANGUAGE_NAME,
            &mut count,
            room.as_mut_ptr(),
            &mut length,
        )
    };
    if answer == 0 {
        return Vec::new();
    }
    // Names with a zero after each, and one more at the end.
    room[..(length as usize).min(room.len())]
        .split(|unit| *unit == 0)
        .filter(|name| !name.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

/// A name such as `Swedish (Sweden)`, in the language of the person.
fn called(id: &str) -> String {
    let id_wide = wide(id);
    // SAFETY: the name ends with zero, and the room is as long as said.
    let name = text(|room, size| unsafe {
        GetLocaleInfoEx(id_wide.as_ptr(), LOCALE_SLOCALIZEDDISPLAYNAME, room, size)
    });
    name.unwrap_or_else(|| id.to_owned())
}

fn formats() -> Option<String> {
    // SAFETY: the room is as long as said.
    text(|room, size| unsafe { GetUserDefaultLocaleName(room, size) })
}

fn region() -> Option<String> {
    // SAFETY: the room is as long as said.
    let code = text(|room, size| unsafe { GetUserDefaultGeoName(room, size) })?;
    let code = wide(&code);
    // SAFETY: the code ends with zero, and the room is as long as said.
    text(|room, size| unsafe { GetGeoInfoEx(code.as_ptr(), GEO_FRIENDLYNAME, room, size) })
}

/// No name of a locale asks for the person's own, with their own changes.
fn preview(now: &SYSTEMTIME) -> Option<Preview> {
    let own = std::ptr::null();
    // SAFETY: the rooms are as long as said.
    let date = text(|room, size| unsafe {
        GetDateFormatEx(own, DATE_LONGDATE, now, std::ptr::null(), room, size, own)
    })?;
    // SAFETY: as above.
    let time = text(|room, size| unsafe {
        GetTimeFormatEx(own, TIME_NOSECONDS, now, std::ptr::null(), room, size)
    })?;
    let value = wide("1234567.89");
    // SAFETY: the value ends with zero, and the room is as long as said.
    let number = text(|room, size| unsafe {
        GetNumberFormatEx(own, 0, value.as_ptr(), std::ptr::null(), room, size)
    })?;
    // SAFETY: as above.
    let money = text(|room, size| unsafe {
        GetCurrencyFormatEx(own, 0, value.as_ptr(), std::ptr::null(), room, size)
    })?;
    Some(Preview {
        date: format!("{date} {time}"),
        number,
        money,
    })
}

pub fn read() -> Result<Status, String> {
    let failed = || "Windows did not say which language is used.".to_owned();
    let language = languages().into_iter().next().ok_or_else(failed)?;
    let formats = formats().ok_or_else(failed)?;
    let locales = [&language, &formats]
        .into_iter()
        .map(|id| Locale {
            id: id.clone(),
            name: called(id),
        })
        .collect();
    let mut now = SYSTEMTIME::default();
    // SAFETY: a room of this function.
    unsafe { GetLocalTime(&mut now) };
    Ok(Status {
        locales,
        mine: Choice {
            language,
            times: formats.clone(),
            formats,
        },
        system: None,
        preview: preview(&now),
        region: region(),
    })
}

pub fn set_mine(_: &Choice) -> Result<(), String> {
    open_page()
}

pub fn set_system(_: &Choice) -> Result<(), String> {
    open_page()
}

pub fn open_page() -> Result<(), String> {
    crate::machine::open_page("regionlanguage")
        .then_some(())
        .ok_or_else(|| "Windows could not open its page for language and region.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_language_and_formats_of_this_computer_are_read() {
        let status = read().unwrap();
        assert!(!status.mine.language.is_empty());
        assert!(status.locales.iter().all(|locale| !locale.name.is_empty()));
        assert!(status.region.is_some());
        let preview = status.preview.unwrap();
        assert!(preview.number.contains('1'), "{}", preview.number);
        assert!(preview.money.contains('1'), "{}", preview.money);
    }
}
