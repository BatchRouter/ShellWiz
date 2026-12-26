//! Texts in the registry of the person, and a way to put them back.
use std::{fs, io, path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{
        HKEY_CURRENT_USER, REG_EXPAND_SZ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    },
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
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

/// Without a text the value is removed.
pub fn write(key: &str, name: &str, text: Option<&str>) -> Result<(), String> {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: the names end with zero, and the text is as long as said.
    let answer = unsafe {
        match text.map(wide) {
            Some(text) => RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_EXPAND_SZ,
                text.as_ptr().cast(),
                size_of_val(text.as_slice()) as u32,
            ),
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()),
        }
    };
    match answer {
        ERROR_SUCCESS => Ok(()),
        ERROR_FILE_NOT_FOUND if text.is_none() => Ok(()),
        error => Err(format!(
            "Windows did not take the choice: {}",
            io::Error::from_raw_os_error(error as i32)
        )),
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
    crate::looks::save(file, &text)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_comes_back_as_it_was() {
        let key = format!(r"Software\ShellWiz test {}", std::process::id());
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
        // SAFETY: only the key of this test.
        unsafe {
            windows_sys::Win32::System::Registry::RegDeleteTreeW(
                HKEY_CURRENT_USER,
                wide(&key).as_ptr(),
            )
        };
    }
}
