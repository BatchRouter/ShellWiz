//! The mouse pointer of Windows. The registry names a file for each form, and
//! the system reads them again when it is told so.
use super::{Kind, Rgb, Status, kind_of, name};
use crate::registry;
use shellwiz_pictures::pointer::{Colors, Form, files};
use std::{
    fs, io,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_SETCURSORS, SPIF_SENDCHANGE, SystemParametersInfoW,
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
/// Windows does not load a moving pointer when one step of it is too long. It
/// took 69 KB, which is all sizes but the largest, and refused 137 KB.
const MOVING: usize = 4;
/// What the registry had before ours, in the settings folder.
const BEFORE: &str = "pointer-before.json";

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
        ours: registry::read(KEY, SET).as_deref().and_then(kind_of),
    })
}

pub fn choose(ours: Option<(Kind, Rgb)>) -> Result<(), String> {
    let settings = shellwiz::settings_dir().ok_or("There is no settings folder.")?;
    let before = settings.join(BEFORE);
    let chosen = registry::read(KEY, SET).unwrap_or_default();
    let Some((kind, accent)) = ours else {
        if kind_of(&chosen).is_none() {
            return Ok(());
        }
        registry::give_back(&before)?;
        return reload();
    };
    if kind_of(&chosen).is_none() {
        let values = NAMES.map(|(name, _)| (KEY, name));
        registry::keep(&before, &[&values[..], &[(KEY, SET)]].concat())?;
    }
    let all = settings.join("pointers");
    let name = name(kind, accent);
    let folder = all.join(&name);
    let paths = write(&folder, kind.colors(accent))
        .map_err(|error| format!("The mouse pointer could not be saved: {error}"))?;
    for (value, path) in paths {
        registry::write(KEY, value, Some(&path.to_string_lossy()))?;
    }
    registry::write(KEY, SET, Some(&name))?;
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
            let sizes = if form.moves() { MOVING } else { SIZES.len() };
            let file = files::windows(form, &SIZES[..sizes], colors);
            crate::looks::save(&path, &file)?;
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
        let wide = |path: &Path| -> Vec<u16> {
            path.to_string_lossy().encode_utf16().chain([0]).collect()
        };
        for (name, path) in write(&folder, Kind::Dark.colors([1, 2, 3])).unwrap() {
            for side in [32, 64, 128] {
                // SAFETY: the path ends with zero, and the pointer is given back.
                let loaded = unsafe {
                    LoadImageW(
                        null_mut(),
                        wide(&path).as_ptr(),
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
