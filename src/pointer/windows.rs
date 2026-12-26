//! The mouse pointer of Windows. The registry names a file for each form, and
//! the system reads them again when it is told so.
use super::{Kind, Rgb, Status, kind_of, name};
use shellwiz_pictures::pointer::{Colors, Form, files};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{
        HKEY_CURRENT_USER, REG_EXPAND_SZ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    },
    UI::WindowsAndMessaging::{SPI_SETCURSORS, SPIF_SENDCHANGE, SystemParametersInfoW},
};

const KEY: &str = r"Control Panel\Cursors";
/// The value without a name says which set of pointers it is.
const SET: &str = "";
/// The names of the system for the forms that it has.
const NAMES: [(&str, Form); 13] = [
    ("Arrow", Form::Arrow),
    ("Help", Form::Help),
    ("AppStarting", Form::Busy),
    ("Wait", Form::Wait),
    ("Crosshair", Form::Cross),
    ("IBeam", Form::Text),
    ("No", Form::Never),
    ("SizeAll", Form::All),
    ("SizeWE", Form::Both(0)),
    ("SizeNWSE", Form::Both(1)),
    ("SizeNS", Form::Both(2)),
    ("SizeNESW", Form::Both(3)),
    ("Hand", Form::Finger),
];
/// As pictures of 32, 48, 64, 96 and 128 pixels.
const SIZES: [u32; 5] = [24, 36, 48, 72, 96];
/// What the registry had before ours, in the settings folder.
const BEFORE: &str = "pointer-before.json";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn value(name: &str) -> Option<String> {
    let mut text = [0_u16; 1024];
    let mut size = size_of_val(&text) as u32;
    // SAFETY: the names end with zero, and the room is as long as said.
    let answer = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(KEY).as_ptr(),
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

fn set_value(name: &str, text: Option<&str>) -> Result<(), String> {
    let (key, name) = (wide(KEY), wide(name));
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
            "Windows did not take the mouse pointer: {}",
            io::Error::from_raw_os_error(error as i32)
        )),
    }
}

/// Lets every program see the new files.
fn reload() -> Result<(), String> {
    // SAFETY: this one takes no value.
    let done = unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), SPIF_SENDCHANGE) };
    if done == 0 {
        let error = io::Error::last_os_error();
        return Err(format!("Windows did not take the mouse pointer: {error}"));
    }
    Ok(())
}

pub fn read() -> Option<Status> {
    Some(Status {
        ours: value(SET).as_deref().and_then(kind_of),
        others: None,
    })
}

pub fn choose(ours: Option<(Kind, Rgb)>) -> Result<(), String> {
    let settings = shellwiz::settings_dir().ok_or("There is no settings folder.")?;
    let before = settings.join(BEFORE);
    let chosen = value(SET).unwrap_or_default();
    let Some((kind, accent)) = ours else {
        if kind_of(&chosen).is_none() {
            return Ok(());
        }
        // Without the file every form gets the one of the system.
        let old: BTreeMap<String, Option<String>> = fs::read(before)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default();
        for (name, _) in NAMES.iter().chain([&(SET, Form::Arrow)]) {
            set_value(name, old.get(*name).and_then(Option::as_deref))?;
        }
        return reload();
    };
    let save = |error: io::Error| format!("The mouse pointer could not be saved: {error}");
    if kind_of(&chosen).is_none() {
        let names = NAMES.iter().map(|(name, _)| *name).chain([SET]);
        let old: BTreeMap<_, _> = names.map(|name| (name, value(name))).collect();
        let text = serde_json::to_vec(&old).map_err(|error| error.to_string())?;
        crate::looks::save(&before, &text).map_err(save)?;
    }
    let all = settings.join("pointers");
    let name = name(kind, accent);
    let folder = all.join(&name);
    let paths = write(&folder, kind.colors(accent)).map_err(save)?;
    for (value, path) in paths {
        set_value(value, Some(&path.to_string_lossy()))?;
    }
    set_value(SET, Some(&name))?;
    reload()?;
    remove_old(&all, &name);
    Ok(())
}

/// Writes the files that are missing and names all of them.
fn write(folder: &Path, colors: Colors) -> io::Result<Vec<(&'static str, PathBuf)>> {
    fs::create_dir_all(folder)?;
    let files = NAMES.map(|(name, form)| {
        let kind = if form.moves() { "ani" } else { "cur" };
        let path = folder.join(format!("{name}.{kind}"));
        if !path.is_file() {
            crate::looks::save(&path, &files::windows(form, &SIZES, colors))?;
        }
        Ok((name, path))
    });
    files.into_iter().collect()
}

/// Removes the files of colors that are no longer in use.
fn remove_old(all: &Path, keep: &str) {
    for entry in fs::read_dir(all).into_iter().flatten().flatten() {
        let name = entry.file_name();
        if name.to_str().and_then(kind_of).is_none() || name == keep {
            continue;
        }
        for (name, _) in NAMES {
            for kind in ["cur", "ani"] {
                let _ = fs::remove_file(entry.path().join(format!("{name}.{kind}")));
            }
        }
        let _ = fs::remove_dir(entry.path());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DestroyCursor, IMAGE_CURSOR, LR_LOADFROMFILE, LoadImageW,
    };

    #[test]
    fn windows_can_load_every_file() {
        let folder = std::env::temp_dir().join(format!("wiz-pointer-{}", std::process::id()));
        for (name, path) in write(&folder, Kind::Dark.colors([1, 2, 3])).unwrap() {
            for side in [32, 64, 128] {
                // SAFETY: the path ends with zero, and the pointer is given back.
                let loaded = unsafe {
                    LoadImageW(
                        null_mut(),
                        wide(&path.to_string_lossy()).as_ptr(),
                        IMAGE_CURSOR,
                        side,
                        side,
                        LR_LOADFROMFILE,
                    )
                };
                assert!(!loaded.is_null(), "{name}: {}", io::Error::last_os_error());
                unsafe { DestroyCursor(loaded.cast()) };
            }
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
