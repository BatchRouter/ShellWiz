//! One change that needs administrator rights: this program is started once
//! more for it, and Windows asks the person first.
use crate::registry::wide;
use windows_sys::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
    UI::{
        Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::SW_HIDE,
    },
};

pub const OPTION: &str = "--as-administrator";

pub fn run(arguments: &[&str]) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|error| error.to_string())?;
    let program = wide(&program.to_string_lossy());
    let line: Vec<_> = [OPTION]
        .iter()
        .chain(arguments)
        .map(|a| quoted(a))
        .collect();
    let line = wide(&line.join(" "));
    let mut ask = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: windows_sys::core::w!("runas"),
        lpFile: program.as_ptr(),
        lpParameters: line.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    // SAFETY: the texts end with zero and live until the call is over.
    if unsafe { ShellExecuteExW(&mut ask) } == 0 || ask.hProcess.is_null() {
        return Err("Nothing was changed, because permission was not given.".into());
    }
    let mut code = 1;
    // SAFETY: the handle is ours and closed once.
    unsafe {
        if WaitForSingleObject(ask.hProcess, INFINITE) == WAIT_OBJECT_0 {
            GetExitCodeProcess(ask.hProcess, &mut code);
        }
        CloseHandle(ask.hProcess);
    }
    (code == 0)
        .then_some(())
        .ok_or_else(|| "Windows did not take the change.".into())
}

/// One argument of a command line, by the rules Windows programs read it with.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for letter in text.chars() {
        match letter {
            '\\' => slashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(letter);
    }
    out.extend(std::iter::repeat_n('\\', slashes));
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stays_one_argument() {
        assert_eq!(quoted("a b"), r#""a b""#);
        assert_eq!(quoted(r#"a" /x "b"#), r#""a\" /x \"b""#);
        assert_eq!(quoted(r"a\"), r#""a\\""#);
    }
}
