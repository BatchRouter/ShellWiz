//! Keeps the shared desktop's Snap Assist prompt disabled only for this run.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_SUCCESS, HANDLE, WAIT_ABANDONED_0,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD,
    REG_NOTIFY_CHANGE_LAST_SET, RegCloseKey, RegDeleteValueW, RegNotifyChangeKeyValue,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateEventW, CreateMutexW, INFINITE, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
    ReleaseMutex, WaitForMultipleObjects, WaitForSingleObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows_sys::core::w;

const KEY: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");
const NAME: *const u16 = w!("SnapAssist");
const MUTEX_NAME: *const u16 = w!(r"Local\ShellWiz.SnapAssist.Guard");

pub fn start_guard() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|error| format!("Finding ShellWiz: {error}"))?;
    Command::new(exe)
        .arg("--snap-guard")
        .arg(std::process::id().to_string())
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Starting the Snap Assist guard: {error}"))
}

pub fn run_guard() -> Result<(), String> {
    let mut args = std::env::args().skip(2);
    let pid = args
        .next()
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|&pid| pid != 0 && pid != std::process::id())
        .ok_or("The Snap Assist guard requires its ShellWiz parent process ID.")?;
    if args.next().is_some() {
        return Err("Unexpected Snap Assist guard argument.".into());
    }

    crate::session::check_watchdog_job()?;
    let parent = open_parent(pid)?;
    let Some(_lock) = acquire_lock(&parent)? else {
        return Ok(());
    };
    let changed = Handle::checked(
        unsafe { CreateEventW(null(), 0, 0, null()) },
        "Creating the Snap Assist notification event",
    )?;
    let mut registry = Registry::open()?;
    if !running(&parent)? {
        return Ok(());
    }
    let Some(original) = apply(&mut registry)? else {
        return Ok(());
    };

    let observed = observe(&registry, &parent, &changed);
    let restored = match &observed {
        Ok(false) => Ok(false),
        Ok(true) | Err(_) => restore(&mut registry, original),
    };
    if matches!(restored, Ok(true)) {
        notify_settings_changed();
    }
    match (observed, restored) {
        (Err(watch_error), Err(restore_error)) => Err(format!("{watch_error}\n{restore_error}")),
        (Err(error), Ok(_)) | (Ok(_), Err(error)) => Err(error),
        (Ok(_), Ok(_)) => Ok(()),
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct RawValue {
    kind: u32,
    bytes: Vec<u8>,
}

struct Original(Option<RawValue>);

trait Preference {
    fn read(&self) -> Result<Option<RawValue>, String>;
    fn write(&mut self, value: Option<&RawValue>) -> Result<(), String>;
}

fn is_disabled(value: Option<&RawValue>) -> bool {
    value.is_some_and(|value| value.kind == REG_DWORD && value.bytes == [0; 4])
}

fn apply(preference: &mut impl Preference) -> Result<Option<Original>, String> {
    let original = preference.read()?;
    if is_disabled(original.as_ref()) {
        return Ok(None);
    }
    preference.write(Some(&RawValue {
        kind: REG_DWORD,
        bytes: vec![0; 4],
    }))?;
    Ok(Some(Original(original)))
}

fn restore(preference: &mut impl Preference, original: Original) -> Result<bool, String> {
    if !is_disabled(preference.read()?.as_ref()) {
        return Ok(false);
    }
    preference.write(original.0.as_ref())?;
    Ok(true)
}

fn observe(registry: &Registry, parent: &Handle, changed: &Handle) -> Result<bool, String> {
    registry.watch(changed)?;
    notify_settings_changed();
    loop {
        if !is_disabled(registry.read()?.as_ref()) {
            // Keep the run lock until the parent exits, even after handing the
            // preference back, so concurrent launches cannot undo the update.
            wait_for_exit(parent)?;
            return Ok(false);
        }
        let handles = [parent.0, changed.0];
        match unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) } {
            WAIT_OBJECT_0 => return Ok(true),
            1 => registry.watch(changed)?,
            _ => {
                return Err(win_error(
                    "Waiting for ShellWiz to exit or Snap Assist to change",
                ));
            }
        }
    }
}

pub(crate) struct Handle(HANDLE);

impl Handle {
    fn checked(handle: HANDLE, description: &str) -> Result<Self, String> {
        if handle.is_null() {
            return Err(win_error(description));
        }
        Ok(Self(handle))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

struct RunLock(Handle);

impl Drop for RunLock {
    fn drop(&mut self) {
        unsafe { ReleaseMutex(self.0.0) };
    }
}

fn acquire_lock(parent: &Handle) -> Result<Option<RunLock>, String> {
    let lock = Handle::checked(
        unsafe { CreateMutexW(null(), 0, MUTEX_NAME) },
        "Opening the Snap Assist guard lock",
    )?;
    let handles = [parent.0, lock.0];
    match unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) } {
        WAIT_OBJECT_0 => Ok(None),
        1 => Ok(Some(RunLock(lock))),
        status if status == WAIT_ABANDONED_0 + 1 => {
            let _abandoned = RunLock(lock);
            Err("The previous Snap Assist guard exited before releasing its settings lock.".into())
        }
        _ => Err(win_error("Waiting for the previous Snap Assist guard")),
    }
}

/// A helper can only be attached to a live copy of this exact binary.
pub(crate) fn open_parent(pid: u32) -> Result<Handle, String> {
    let parent = Handle::checked(
        unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )
        },
        "Opening the ShellWiz parent process",
    )?;
    let mut buffer = vec![0u16; 32_768];
    let mut count = buffer.len() as u32;
    if unsafe { QueryFullProcessImageNameW(parent.0, 0, buffer.as_mut_ptr(), &mut count) } == 0 {
        return Err(win_error("Checking the ShellWiz parent executable"));
    }
    let image = PathBuf::from(OsString::from_wide(&buffer[..count as usize]));
    let expected = std::env::current_exe()
        .and_then(|path| path.canonicalize())
        .map_err(|error| format!("Resolving the ShellWiz executable: {error}"))?;
    let actual = image
        .canonicalize()
        .map_err(|error| format!("Resolving the parent executable: {error}"))?;
    if !actual
        .to_string_lossy()
        .eq_ignore_ascii_case(&expected.to_string_lossy())
    {
        return Err("The helper must be owned by this ShellWiz executable.".into());
    }
    Ok(parent)
}

pub(crate) fn running(parent: &Handle) -> Result<bool, String> {
    match unsafe { WaitForSingleObject(parent.0, 0) } {
        WAIT_OBJECT_0 => Ok(false),
        WAIT_TIMEOUT => Ok(true),
        _ => Err(win_error("Checking whether ShellWiz is still running")),
    }
}

fn wait_for_exit(parent: &Handle) -> Result<(), String> {
    if unsafe { WaitForSingleObject(parent.0, INFINITE) } == WAIT_OBJECT_0 {
        Ok(())
    } else {
        Err(win_error("Waiting for ShellWiz to exit"))
    }
}

struct Registry(HKEY);

impl Registry {
    fn open() -> Result<Self, String> {
        let mut key = null_mut();
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                KEY,
                0,
                KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_NOTIFY,
                &mut key,
            )
        };
        check_status(status, "Opening the Windows Snap Assist preference")?;
        Ok(Self(key))
    }

    fn watch(&self, changed: &Handle) -> Result<(), String> {
        check_status(
            unsafe { RegNotifyChangeKeyValue(self.0, 0, REG_NOTIFY_CHANGE_LAST_SET, changed.0, 1) },
            "Watching the Windows Snap Assist preference",
        )
    }
}

impl Drop for Registry {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}

impl Preference for Registry {
    fn read(&self) -> Result<Option<RawValue>, String> {
        let mut size = 0;
        let status =
            unsafe { RegQueryValueExW(self.0, NAME, null(), null_mut(), null_mut(), &mut size) };
        if status == ERROR_FILE_NOT_FOUND {
            return Ok(None);
        }
        check_status(status, "Measuring the Windows Snap Assist preference")?;

        for _ in 0..3 {
            if size > 65_536 {
                return Err(
                    "The Windows Snap Assist preference is too large to preserve safely.".into(),
                );
            }
            let mut kind = 0;
            let mut bytes = vec![0; size as usize];
            let status = unsafe {
                RegQueryValueExW(
                    self.0,
                    NAME,
                    null(),
                    &mut kind,
                    bytes.as_mut_ptr(),
                    &mut size,
                )
            };
            match status {
                ERROR_SUCCESS => {
                    bytes.truncate(size as usize);
                    return Ok(Some(RawValue { kind, bytes }));
                }
                ERROR_FILE_NOT_FOUND => return Ok(None),
                ERROR_MORE_DATA => {}
                _ => {
                    return Err(reg_error(
                        status,
                        "Reading the Windows Snap Assist preference",
                    ));
                }
            }
        }
        Err("The Windows Snap Assist preference changed repeatedly while being read.".into())
    }

    fn write(&mut self, value: Option<&RawValue>) -> Result<(), String> {
        match value {
            Some(value) => check_status(
                unsafe {
                    RegSetValueExW(
                        self.0,
                        NAME,
                        0,
                        value.kind,
                        value.bytes.as_ptr(),
                        value.bytes.len() as u32,
                    )
                },
                "Updating the Windows Snap Assist preference",
            ),
            None => match unsafe { RegDeleteValueW(self.0, NAME) } {
                ERROR_FILE_NOT_FOUND | ERROR_SUCCESS => Ok(()),
                status => Err(reg_error(
                    status,
                    "Removing the temporary Windows Snap Assist preference",
                )),
            },
        }
    }
}

fn notify_settings_changed() {
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            w!("Advanced") as isize,
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            100,
            null_mut(),
        );
    }
}

fn check_status(status: u32, description: &str) -> Result<(), String> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(reg_error(status, description))
    }
}

fn reg_error(status: u32, description: &str) -> String {
    format!(
        "{description}: {}",
        io::Error::from_raw_os_error(status as i32)
    )
}

fn win_error(description: &str) -> String {
    format!("{description}: {}", io::Error::last_os_error())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        value: Option<RawValue>,
        writes: usize,
        read_error: bool,
        write_error: bool,
    }

    impl Preference for Mock {
        fn read(&self) -> Result<Option<RawValue>, String> {
            if self.read_error {
                return Err("mock read failure".into());
            }
            Ok(self.value.clone())
        }

        fn write(&mut self, value: Option<&RawValue>) -> Result<(), String> {
            if self.write_error {
                return Err("mock write failure".into());
            }
            self.writes += 1;
            self.value = value.cloned();
            Ok(())
        }
    }

    fn dword(value: u32) -> RawValue {
        RawValue {
            kind: REG_DWORD,
            bytes: value.to_le_bytes().to_vec(),
        }
    }

    #[test]
    fn restores_absence() {
        let mut mock = Mock::default();
        let original = apply(&mut mock).unwrap().unwrap();
        assert_eq!(mock.value, Some(dword(0)));
        assert!(restore(&mut mock, original).unwrap());
        assert_eq!(mock.value, None);
        assert_eq!(mock.writes, 2);
    }

    #[test]
    fn restores_the_exact_type_and_bytes() {
        let raw = RawValue {
            kind: 3,
            bytes: vec![0xA0, 0, 0xC5, 0xFF],
        };
        let mut mock = Mock {
            value: Some(raw.clone()),
            ..Default::default()
        };
        let original = apply(&mut mock).unwrap().unwrap();
        assert!(restore(&mut mock, original).unwrap());
        assert_eq!(mock.value, Some(raw));
    }

    #[test]
    fn preserves_an_existing_disabled_value_and_external_changes() {
        let mut mock = Mock {
            value: Some(dword(0)),
            ..Default::default()
        };
        assert!(apply(&mut mock).unwrap().is_none());
        assert_eq!(mock.writes, 0);

        mock.value = Some(dword(1));
        let original = apply(&mut mock).unwrap().unwrap();
        mock.value = Some(dword(2));
        assert!(!restore(&mut mock, original).unwrap());
        assert_eq!(mock.value, Some(dword(2)));
        assert_eq!(mock.writes, 1);
    }

    #[test]
    fn errors_do_not_guess_a_restore_value() {
        let mut mock = Mock {
            read_error: true,
            ..Default::default()
        };
        assert!(apply(&mut mock).is_err());
        assert_eq!(mock.writes, 0);

        mock.read_error = false;
        mock.write_error = true;
        assert!(apply(&mut mock).is_err());
        assert_eq!(mock.value, None);

        mock.write_error = false;
        let original = apply(&mut mock).unwrap().unwrap();
        mock.read_error = true;
        assert!(restore(&mut mock, original).is_err());
        assert_eq!(mock.writes, 1);
    }
}
