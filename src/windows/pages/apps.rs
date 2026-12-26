//! Default apps, startup apps and installed apps on Windows. What a connected
//! device does is left to the system, see `pages/apps/no_media.rs`.
use crate::registry::wide;
use std::path::Path;
use windows_sys::Win32::UI::Shell::{
    ASSOCF_IS_PROTOCOL, ASSOCF_NONE, ASSOCSTR, ASSOCSTR_EXECUTABLE, ASSOCSTR_FRIENDLYAPPNAME,
    AssocQueryStringW,
};

#[path = "apps/installed.rs"]
mod installed;
#[path = "apps/startup.rs"]
mod startup;
pub use installed::{
    Installed, Plan, Source, installed, needs_plan, note, others, plan, removable, remove,
};
pub use startup::{
    DELAYS, Startup, add_command, add_startup, approve_elevated, remove_startup, set_delay,
    set_startup, startable, startup,
};

/// Windows lets only the person choose the app for a kind of file.
pub const CHOOSES: bool = false;
pub const REMOVING: &str = "Removing the app. Windows may ask for permission.";

/// An index into `ROLES`.
pub type Job = usize;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug)]
pub struct Role {
    pub job: Job,
    pub name: &'static str,
    pub current: Option<App>,
    pub apps: Vec<App>,
}

/// A file ending, or a kind of link without the dot.
const ROLES: [(&str, &str); 12] = [
    ("Web browser", "https"),
    ("Mail", "mailto"),
    ("Calendar", ".ics"),
    ("Photos", ".jpg"),
    ("Music", ".mp3"),
    ("Video", ".mp4"),
    ("PDF", ".pdf"),
    ("Documents", ".docx"),
    ("Spreadsheets", ".xlsx"),
    ("Presentations", ".pptx"),
    ("Text files", ".txt"),
    ("Archives", ".zip"),
];

fn ask(kind: &str, what: ASSOCSTR) -> Option<String> {
    let flags = if kind.starts_with('.') {
        ASSOCF_NONE
    } else {
        ASSOCF_IS_PROTOCOL
    };
    let mut text = [0_u16; 1024];
    let mut length = text.len() as u32;
    // SAFETY: the texts end with zero, and the room is as long as said.
    let answer = unsafe {
        AssocQueryStringW(
            flags,
            what,
            wide(kind).as_ptr(),
            std::ptr::null(),
            text.as_mut_ptr(),
            &mut length,
        )
    };
    let end = text.iter().position(|unit| *unit == 0)?;
    (answer == 0 && end > 0).then(|| String::from_utf16_lossy(&text[..end]))
}

/// The name of the app that opens a kind. Without one, Windows names its own
/// window that asks, which counts as none.
fn opens(kind: &str) -> Option<String> {
    let program = ask(kind, ASSOCSTR_EXECUTABLE);
    if program.is_some_and(|path| path.to_ascii_lowercase().ends_with(r"\openwith.exe")) {
        return None;
    }
    ask(kind, ASSOCSTR_FRIENDLYAPPNAME)
}

pub fn roles() -> Vec<Role> {
    let role = |(job, &(name, kind)): (usize, &(&'static str, &str))| Role {
        job,
        name,
        current: opens(kind).map(|name| App {
            id: String::new(),
            name,
        }),
        apps: Vec::new(),
    };
    ROLES.iter().enumerate().map(role).collect()
}

pub fn choose(_: Job, _: &str) -> Result<(), String> {
    open_choices()
}

/// The page of the system where the person chooses.
pub fn open_choices() -> Result<(), String> {
    crate::machine::open_page("defaultapps")
        .then_some(())
        .ok_or_else(|| "Windows could not open its page for default apps.".into())
}

/// A path as the zero-ended text Windows wants.
fn wide_path(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computer_says_what_opens_a_text_file_and_a_link() {
        let roles = roles();
        assert_eq!(roles.len(), ROLES.len());
        let of = |name| roles.iter().find(|role| role.name == name).unwrap();
        // Which kinds have an app differs between the machines.
        assert!(of("Web browser").current.is_some() || of("Text files").current.is_some());
        assert_eq!(opens(".shellwiz-nothing-opens-this"), None);
    }
}
