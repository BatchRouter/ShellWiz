//! The desktop's background picture and its slideshow.
use crate::{
    control,
    desktop_picture::{file, is_picture, schema},
    displays,
};
use eframe::egui::ColorImage;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub use crate::desktop_picture::{Mode, Own};
pub use control::pick_file;

const CINNAMON: &str = "org.cinnamon.desktop.background";
const SLIDESHOW: &str = "org.cinnamon.desktop.background.slideshow";
const GNOME: &str = "org.gnome.desktop.background";
pub const PICTURES: &[&str] = &["*.jpg", "*.jpeg", "*.png"];
const MOST: usize = 200;

#[derive(Clone, Default)]
pub struct Status {
    pub current: Option<PathBuf>,
    pub fit: String,
    /// `None` on desktops without a slideshow.
    pub slideshow: Option<Slideshow>,
    pub pictures: Vec<PathBuf>,
    /// What we show in place of the system's picture.
    pub own: Own,
    /// The names of the displays.
    pub displays: Vec<String>,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Slideshow {
    pub on: bool,
    pub minutes: u32,
    pub random: bool,
}

pub enum Change {
    Picture(PathBuf),
    Fit(&'static str),
    Slideshow(Slideshow),
    Own(Own),
}

pub fn read() -> Option<Status> {
    let schema = schema()?;
    let slideshow = (schema == CINNAMON && control::has_key(SLIDESHOW, "slideshow-enabled"))
        .then(|| {
            Some(Slideshow {
                on: control::get(SLIDESHOW, "slideshow-enabled").ok()? == "true",
                minutes: control::get(SLIDESHOW, "delay").ok()?.parse().ok()?,
                random: control::get(SLIDESHOW, "random-order").ok()? == "true",
            })
        })
        .flatten();
    let current = control::get(schema, "picture-uri")
        .ok()
        .and_then(|uri| file(&uri));
    let mut pictures = pictures();
    // Show what is in use first, also when it is somewhere else.
    if let Some(current) = current.as_ref().filter(|path| path.is_file()) {
        pictures.retain(|path| path != current);
        pictures.insert(0, current.clone());
    }
    Some(Status {
        current,
        fit: control::get(schema, "picture-options").unwrap_or_default(),
        slideshow,
        pictures,
        own: Own::load(),
        displays: displays::all()
            .unwrap_or_default()
            .into_iter()
            .map(|display| display.device)
            .collect(),
    })
}

pub fn apply(change: Change) -> Result<(), String> {
    if let Change::Own(own) = change {
        return own.store();
    }
    let schema = schema().ok_or("This desktop keeps its background somewhere else.")?;
    match change {
        Change::Picture(path) => {
            let uri = control::text(&uri(&path));
            if schema == GNOME && control::has_key(GNOME, "picture-uri-dark") {
                control::set(schema, "picture-uri-dark", &uri)?;
            }
            // A running slideshow would replace the choice right away.
            if schema == CINNAMON && control::has_key(SLIDESHOW, "slideshow-enabled") {
                control::set(SLIDESHOW, "slideshow-enabled", "false")?;
            }
            control::set(schema, "picture-uri", &uri)
        }
        Change::Fit(fit) => control::set(schema, "picture-options", &control::text(fit)),
        Change::Slideshow(show) => {
            control::set(SLIDESHOW, "delay", &show.minutes.to_string())?;
            control::set(SLIDESHOW, "random-order", &show.random.to_string())?;
            control::set(SLIDESHOW, "slideshow-enabled", &show.on.to_string())
        }
        // Saved above.
        Change::Own(_) => Ok(()),
    }
}

/// Lets the person choose a folder. `None` when they cancel.
pub fn pick_folder(title: &str) -> Result<Option<PathBuf>, String> {
    let picked = Command::new("zenity")
        .args([
            "--file-selection",
            "--directory",
            &format!("--title={title}"),
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "No window for choosing folders is installed.".to_owned())?;
    let path = String::from_utf8_lossy(&picked.stdout);
    let path = path.trim_end_matches('\n');
    Ok((picked.status.success() && !path.is_empty()).then(|| path.into()))
}

/// The system's pictures and the person's own, by name.
fn pictures() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let own = shellwiz::catalog::places()
        .into_iter()
        .find(|place| place.label == "Pictures")
        .map(|place| place.path);
    if let Some(own) = own {
        collect(&own, 0, &mut found);
    }
    collect(Path::new("/usr/share/backgrounds"), 2, &mut found);
    found.truncate(MOST);
    found
}

fn collect(folder: &Path, deeper: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    let mut paths: Vec<_> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort_unstable();
    for path in paths {
        if path.is_dir() {
            if deeper > 0 {
                collect(&path, deeper - 1, found);
            }
        } else if is_picture(&path) {
            found.push(path);
        }
    }
}

/// A small copy, cut to the shape of a display.
pub fn thumbnail(path: &Path, width: u32, height: u32) -> Option<ColorImage> {
    let picture = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let small = picture.thumbnail(width * 2, height * 2).resize_to_fill(
        width,
        height,
        image::imageops::FilterType::Triangle,
    );
    let pixels = small.to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [width as usize, height as usize],
        pixels.as_raw(),
    ))
}

fn uri(path: &Path) -> String {
    use std::{fmt::Write, os::unix::ffi::OsStrExt};
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            uri.push(byte.into());
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_survive_spaces_and_other_letters() {
        let path = Path::new("/home/example/Bilder/höst & sol 100%.jpg");
        let address = uri(path);
        assert_eq!(
            address,
            "file:///home/example/Bilder/h%C3%B6st%20%26%20sol%20100%25.jpg"
        );
        assert_eq!(file(&address).as_deref(), Some(path));
    }

    #[test]
    fn only_pictures_that_can_be_shown_are_offered() {
        assert!(is_picture(Path::new("/a/b.JPG")));
        assert!(is_picture(Path::new("/a/b.png")));
        assert!(!is_picture(Path::new("/a/Credits")));
        assert!(!is_picture(Path::new("/a/b.xml")));
    }
}
