//! The processes of an installed program.
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::Path};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE, WPARAM},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
            QueryFullProcessImageNameW, TerminateProcess,
        },
    },
    UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId, PostMessageW, WM_APP},
};
use windows_sys::core::w;

/// What `native::notify` and `bars::EXIT` are in the taskbar. Released
/// versions know them, so they stay as they are.
const REQUEST: u32 = WM_APP + 720;
const EXIT: WPARAM = 7;

/// The numbers of the processes. Ends them when asked to.
fn processes(program: &Path, end: bool) -> Vec<u32> {
    let mut found = Vec::new();
    let Ok(program) = std::fs::canonicalize(program) else {
        return found;
    };
    // SAFETY: every handle is checked, and closed once.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(list, &mut entry);
        while more != 0 {
            let rights =
                PROCESS_QUERY_LIMITED_INFORMATION | if end { PROCESS_TERMINATE } else { 0 };
            let process = OpenProcess(rights, 0, entry.th32ProcessID);
            if !process.is_null() {
                let mut name = [0; 1024];
                let mut length = name.len() as u32;
                if QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut length) != 0 {
                    let path = OsString::from_wide(&name[..length as usize]);
                    if std::fs::canonicalize(path).is_ok_and(|path| path == program) {
                        found.push(entry.th32ProcessID);
                        if end {
                            TerminateProcess(process, 1);
                        }
                    }
                }
                CloseHandle(process);
            }
            more = Process32NextW(list, &mut entry);
        }
        CloseHandle(list);
    }
    found
}

/// Ends every process of this program at once.
pub fn end_all(program: &Path) {
    processes(program, true);
}

pub fn any(program: &Path) -> bool {
    !processes(program, false).is_empty()
}

/// Asks the taskbar to close, as its own button does. Its guards then bring
/// back what it changed in Windows, so nothing may be ended by force here.
pub fn ask_to_close(program: &Path) {
    let ours = processes(program, false);
    let mut window = std::ptr::null_mut();
    loop {
        // SAFETY: the title is a constant, and a window that is gone is only not found.
        unsafe {
            window = FindWindowExW(
                std::ptr::null_mut(),
                window,
                std::ptr::null(),
                w!("ShellWiz Taskbar"),
            );
            if window.is_null() {
                return;
            }
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            if ours.contains(&owner) {
                PostMessageW(window, REQUEST, EXIT, 0);
            }
        }
    }
}
