//! A small, soft copy of the background for the lock screen, which opens no
//! picture files itself. The layout is described in LoginWiz.
use eframe::egui::ColorImage;
use std::{fs, io, path::PathBuf};

fn path() -> Option<PathBuf> {
    let cache = shellwiz::native::absolute("XDG_CACHE_HOME")
        .or_else(|| Some(shellwiz::native::absolute("HOME")?.join(".cache")))?;
    Some(cache.join("loginwiz/ground"))
}

/// Keeps this picture for the lock screen, or takes the last one away.
pub fn keep(picture: Option<&ColorImage>) {
    // The lock screen keeps what it has while somebody only tries this out.
    let Some(path) = path().filter(|_| shellwiz::native::trial().is_none()) else {
        return;
    };
    let done = match picture.and_then(crate::depth::soft::soft) {
        Some(small) if fs::read(&path).is_ok_and(|now| now == *small.as_raw()) => Ok(()),
        Some(small) => crate::widgets::replace(&path, small.as_raw()),
        None => fs::remove_file(&path).or_else(|error| match error.kind() {
            io::ErrorKind::NotFound => Ok(()),
            _ => Err(error),
        }),
    };
    if let Err(error) = done {
        crate::log(&format!("The picture for the lock screen: {error}"));
    }
}
