//! The windows that show files: a folder, or one picture or PDF.
use crate::native;
use shellwiz::files;
use std::{env, path::PathBuf};

fn named() -> Option<PathBuf> {
    env::args_os().nth(2).map(Into::into)
}

pub fn browse() -> Result<(), String> {
    let folder = named().or_else(env::home_dir).ok_or("Missing folder")?;
    // Other programs may pass an address, or the file to show in its folder.
    #[cfg(target_os = "linux")]
    let folder = match files::addressed(folder) {
        file if file.is_file() => file.parent().map_or(file.clone(), Into::into),
        folder => folder,
    };
    native::init_dpi();
    files::run(folder)
}

/// Shows one picture or PDF, and the others of its folder with the arrow keys.
/// Started without one it shows the folder for pictures.
pub fn view() -> Result<(), String> {
    let Some(file) = named() else {
        native::init_dpi();
        let places = shellwiz::catalog::places();
        let pictures = places.into_iter().find(|place| place.label == "Pictures");
        let folder = pictures.map(|place| place.path).or_else(env::home_dir);
        return files::run(folder.ok_or("Missing folder")?);
    };
    #[cfg(target_os = "linux")]
    let file = files::addressed(file);
    native::init_dpi();
    files::view(file)
}

/// The open and save window that another app asked for.
#[cfg(target_os = "linux")]
pub use files::choose;
