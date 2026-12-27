//! The registry: texts of the person with a way to put them back, and the
//! keys that the settings pages read and change.
use std::{fs, io, path::Path, ptr::null_mut};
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

/// An empty name is the value that a key has without one.
pub fn read(key: &str, name: &str) -> Option<String> {
    let mut text = [0_u16; 1024];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the names end with zero, and the room is as long as said.
    let answer = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
            null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    let end = text.iter().position(|unit| *unit == 0)?;
    (answer == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&text[..end]))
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

fn bytes_of(text: &str) -> Vec<u8> {
    wide(text)
        .iter()
        .flat_map(|unit| unit.to_le_bytes())
        .collect()
}

pub fn set_text(root: HKEY, path: &str, name: &str, text: &str) -> Result<(), String> {
    set(root, path, name, REG_SZ, &bytes_of(text))
}

/// A value that is not there counts as removed.
pub fn remove(root: HKEY, path: &str, name: &str) -> Result<(), String> {
    // SAFETY: the names end with zero.
    match unsafe { RegDeleteKeyValueW(root, wide(path).as_ptr(), wide(name).as_ptr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        answer => result(answer),
    }
}

/// Removes a key with everything in it. One that is not there counts as removed.
#[allow(dead_code, reason = "only setup removes keys")]
pub fn remove_key(root: HKEY, path: &str) -> Result<(), String> {
    // SAFETY: the path ends with zero.
    match unsafe { RegDeleteTreeW(root, wide(path).as_ptr()) } {
        ERROR_FILE_NOT_FOUND => Ok(()),
        answer => result(answer),
    }
}

/// Without a text the value is removed.
pub fn write(key: &str, name: &str, text: Option<&str>) -> Result<(), String> {
    match text {
        Some(text) => set(HKEY_CURRENT_USER, key, name, REG_EXPAND_SZ, &bytes_of(text)),
        None => remove(HKEY_CURRENT_USER, key, name),
    }
}

/// Key, name and text.
type Kept = Vec<(String, String, Option<String>)>;

/// Keeps what these values are now in a file.
pub fn keep(file: &Path, values: &[(&str, &str)]) -> Result<(), String> {
    let kept: Kept = values
        .iter()
        .map(|(key, name)| ((*key).into(), (*name).into(), read(key, name)))
        .collect();
    let text = serde_json::to_vec(&kept).map_err(|error| error.to_string())?;
    file.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| wiz_base::save::replace(file, &text))
        .map_err(|error| format!("The choice from before could not be kept: {error}"))
}

/// Puts back what `keep` kept.
pub fn give_back(file: &Path) -> Result<(), String> {
    let missing = "Nothing is known about the choice from before.";
    let text = fs::read(file).map_err(|_| missing)?;
    let kept: Kept = serde_json::from_slice(&text).map_err(|_| missing)?;
    for (key, name, text) in kept {
        write(&key, &name, text.as_deref())?;
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_comes_back_as_it_was() {
        let test = TestKey::new("texts");
        let key = test.0.clone();
        let file = std::env::temp_dir().join(format!("wiz-registry-{}", std::process::id()));
        write(&key, "a", Some("%HOME%\\one")).unwrap();
        keep(&file, &[(&key, "a"), (&key, "b")]).unwrap();
        for name in ["a", "b"] {
            write(&key, name, Some("two")).unwrap();
        }
        assert_eq!(read(&key, "b").as_deref(), Some("two"));
        give_back(&file).unwrap();
        assert_eq!(read(&key, "a").as_deref(), Some("%HOME%\\one"));
        assert_eq!(read(&key, "b"), None);
        fs::remove_file(file).unwrap();
    }
}
