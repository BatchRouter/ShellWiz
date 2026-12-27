//! Which of ours was chosen.
use super::Kind;

/// On Linux it is one of the modes of what is behind the icons.
#[cfg(target_os = "linux")]
mod stored {
    use super::*;
    use crate::desktop_picture::{Mode, Own};

    pub use crate::desktop_picture::path;

    pub fn load() -> Option<Kind> {
        let own = Own::load();
        (own.mode == Mode::Ours).then_some(own.ours)
    }

    pub fn store(kind: Kind) -> Result<(), String> {
        let own = Own {
            mode: Mode::Ours,
            ours: kind,
            ..Own::load()
        };
        own.store()
    }
}

/// Elsewhere the name is all there is to keep.
#[cfg(not(target_os = "linux"))]
mod stored {
    use super::*;
    use std::{fs, path::PathBuf};

    pub fn path() -> Option<PathBuf> {
        shellwiz::settings_dir().map(|folder| folder.join("our-picture.txt"))
    }

    pub fn load() -> Option<Kind> {
        let name = fs::read_to_string(path()?).ok()?;
        Some(Kind::read(name.trim()))
    }

    pub fn store(kind: Kind) -> Result<(), String> {
        let path = path().ok_or("There is no folder for settings.")?;
        let save = || {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            // Another program reads it at any time.
            let draft = path.with_extension("new");
            fs::write(&draft, kind.name())?;
            fs::rename(draft, &path)
        };
        save().map_err(|error| format!("The background could not be saved: {error}"))
    }

    /// Back to the painting of the desktop.
    pub fn remove() -> Result<(), String> {
        let Some(path) = path() else { return Ok(()) };
        match fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("The background could not be saved: {error}"))
            }
            _ => Ok(()),
        }
    }
}

pub use stored::*;
