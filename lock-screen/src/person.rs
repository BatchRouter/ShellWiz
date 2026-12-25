//! Whose screen this is, and what time it is.
use std::{ffi::CStr, mem::MaybeUninit, ptr};

pub struct Person {
    pub login: String,
    /// The full name, or the login name when there is none.
    pub name: String,
}

/// The person who runs this program. The environment is not asked, because
/// any program can change it.
pub fn person() -> Option<Person> {
    // SAFETY: nothing else in this process reads the list of people, so the
    // entry stays valid until it is copied.
    let (login, about) = unsafe {
        let entry = libc::getpwuid(libc::getuid()).as_ref()?;
        let text = |from: *const libc::c_char| {
            (!from.is_null()).then(|| CStr::from_ptr(from).to_string_lossy().into_owned())
        };
        (text(entry.pw_name)?, text(entry.pw_gecos))
    };
    let name = full_name(about.as_deref().unwrap_or_default(), &login);
    Some(Person { login, name })
}

/// The name is the part before the first comma. `&` stands for the login name.
fn full_name(about: &str, login: &str) -> String {
    let name = about.split(',').next().unwrap_or_default().trim();
    if name.is_empty() {
        return login.into();
    }
    let mut capital = login.chars();
    let capital = capital
        .next()
        .map(|first| first.to_uppercase().chain(capital).collect::<String>());
    name.replace('&', &capital.unwrap_or_default())
}

/// The time and the date, in the way of the person's language.
pub fn now() -> (String, String) {
    // SAFETY: the calls fill `parts` before it is read, and the texts end with
    // a zero. A language that is not installed changes nothing.
    unsafe {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            libc::setlocale(libc::LC_TIME, c"".as_ptr());
        });
        let mut parts = MaybeUninit::<libc::tm>::zeroed();
        let seconds = libc::time(ptr::null_mut());
        libc::localtime_r(&seconds, parts.as_mut_ptr());
        let parts = parts.assume_init();
        let text = |format: &CStr| {
            let mut room = [0_u8; 128];
            let length = libc::strftime(room.as_mut_ptr().cast(), 128, format.as_ptr(), &parts);
            String::from_utf8_lossy(&room[..length]).into_owned()
        };
        (text(c"%H:%M"), text(c"%A, %-d %B"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_found_in_every_kind_of_entry() {
        assert_eq!(full_name("Ada Lovelace,,,", "ada"), "Ada Lovelace");
        assert_eq!(full_name("", "ada"), "ada");
        assert_eq!(full_name(" ,room 5", "ada"), "ada");
        assert_eq!(full_name("& Lovelace", "ada"), "Ada Lovelace");
    }

    #[test]
    fn the_time_has_hours_and_minutes() {
        let (time, date) = now();
        assert_eq!((time.len(), time.as_bytes()[2]), (5, b':'));
        assert!(date.contains(' '));
    }
}
