//! Reading and writing the registry for the settings pages.
use std::{io, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::*,
};

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn from_wide(units: &[u16]) -> String {
    let end = units.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&units[..end.unwrap_or(units.len())])
}

/// An open key.
pub struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: opened by `open` and closed once.
        unsafe { RegCloseKey(self.0) };
    }
}

impl Key {
    /// `view` is 0, or one of the two `KEY_WOW64` flags.
    pub fn open(root: HKEY, path: &str, view: u32) -> Option<Self> {
        let mut key = null_mut();
        // SAFETY: the path ends with zero and the key has room.
        let answer =
            unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, KEY_READ | view, &mut key) };
        (answer == ERROR_SUCCESS).then_some(Self(key))
    }

    pub fn subkeys(&self) -> Vec<String> {
        let mut found = Vec::new();
        // The longest name of a key is 255.
        let mut name = [0_u16; 256];
        for index in 0.. {
            let mut length = name.len() as u32;
            // SAFETY: the room is as long as said.
            let answer = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    name.as_mut_ptr(),
                    &mut length,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if answer != ERROR_SUCCESS {
                break;
            }
            found.push(from_wide(&name[..length as usize]));
        }
        found
    }

    /// The names of the values.
    pub fn names(&self) -> Vec<String> {
        let mut found = Vec::new();
        let mut name = vec![0_u16; 16_384];
        for index in 0.. {
            let mut length = name.len() as u32;
            // SAFETY: the room is as long as said, and nothing else is asked for.
            let answer = unsafe {
                RegEnumValueW(
                    self.0,
                    index,
                    name.as_mut_ptr(),
                    &mut length,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if answer != ERROR_SUCCESS {
                break;
            }
            found.push(from_wide(&name[..length as usize]));
        }
        found
    }

    fn value(&self, name: &str, kinds: u32) -> Option<Vec<u8>> {
        let name = wide(name);
        let mut size = 0;
        let ask = |data: *mut u8, size: &mut u32| {
            // SAFETY: the name ends with zero, and the room is as long as said.
            unsafe {
                RegGetValueW(
                    self.0,
                    null_mut(),
                    name.as_ptr(),
                    kinds | RRF_NOEXPAND,
                    null_mut(),
                    data.cast(),
                    size,
                )
            }
        };
        if ask(null_mut(), &mut size) != ERROR_SUCCESS {
            return None;
        }
        let mut data = vec![0; size as usize];
        (ask(data.as_mut_ptr(), &mut size) == ERROR_SUCCESS).then(|| {
            data.truncate(size as usize);
            data
        })
    }

    pub fn text(&self, name: &str) -> Option<String> {
        let data = self.value(name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ)?;
        let units: Vec<_> = data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        Some(from_wide(&units))
    }

    pub fn number(&self, name: &str) -> Option<u32> {
        let data = self.value(name, RRF_RT_REG_DWORD)?;
        Some(u32::from_le_bytes(data.try_into().ok()?))
    }

    pub fn bytes(&self, name: &str) -> Option<Vec<u8>> {
        self.value(name, RRF_RT_REG_BINARY)
    }
}

fn result(answer: u32) -> Result<(), String> {
    match answer {
        ERROR_SUCCESS => Ok(()),
        error => Err(format!(
            "Windows did not take the choice: {}",
            io::Error::from_raw_os_error(error as i32)
        )),
    }
}

/// Makes the key when it is missing.
pub fn set(root: HKEY, path: &str, name: &str, kind: u32, data: &[u8]) -> Result<(), String> {
    // SAFETY: the names end with zero, and the data is as long as said.
    result(unsafe {
        RegSetKeyValueW(
            root,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            kind,
            data.as_ptr().cast(),
            data.len() as u32,
        )
    })
}

pub fn set_text(root: HKEY, path: &str, name: &str, text: &str) -> Result<(), String> {
    let data: Vec<u8> = wide(text).iter().flat_map(|u| u.to_le_bytes()).collect();
    set(root, path, name, REG_SZ, &data)
}

/// A value that is not there counts as removed.
pub fn remove(root: HKEY, path: &str, name: &str) -> Result<(), String> {
    // SAFETY: the names end with zero.
    match unsafe { RegDeleteKeyValueW(root, wide(path).as_ptr(), wide(name).as_ptr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        answer => result(answer),
    }
}

/// A key of the person that a test makes for itself and removes again.
#[cfg(test)]
pub struct TestKey(pub String);

#[cfg(test)]
impl TestKey {
    pub fn new(name: &str) -> Self {
        Self(format!(
            r"Software\ShellWiz test {name} {}",
            std::process::id()
        ))
    }
}

#[cfg(test)]
impl Drop for TestKey {
    fn drop(&mut self) {
        // SAFETY: only the key of this test.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(&self.0).as_ptr()) };
    }
}
