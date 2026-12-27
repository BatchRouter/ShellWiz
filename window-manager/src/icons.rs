//! The icon of an app, found by the name of its windows.

use std::path::{Path, PathBuf};

use egui::ColorImage;

/// Largest first: a header is small, but screens can be very sharp.
const SIZES: [&str; 5] = ["128x128", "64x64", "48x48", "96x96", "32x32"];

pub fn find(app: &str) -> Option<ColorImage> {
    let entry = desktop_entry(app);
    let name = entry.as_deref().and_then(icon_name);
    let name = name.as_deref().unwrap_or(app);
    if name.is_empty() {
        return None;
    }
    if name.starts_with('/') {
        return read(Path::new(name));
    }
    let folders = data_folders();
    let in_theme = SIZES.iter().flat_map(|size| {
        folders
            .iter()
            .map(move |folder| folder.join(format!("icons/hicolor/{size}/apps/{name}.png")))
    });
    let loose = folders
        .iter()
        .map(|folder| folder.join(format!("pixmaps/{name}.png")));
    in_theme.chain(loose).find_map(|path| read(&path))
}

fn data_folders() -> Vec<PathBuf> {
    let own = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/share")));
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let system = if system.is_empty() {
        "/usr/local/share:/usr/share".into()
    } else {
        system
    };
    own.into_iter()
        .chain(system.split(':').map(PathBuf::from))
        .collect()
}

/// The text of the desktop file that belongs to `app`.
fn desktop_entry(app: &str) -> Option<String> {
    // The name comes from the app, so it must not lead out of the folder.
    if app.is_empty() || app.contains('/') || app.starts_with('.') {
        return None;
    }
    let names = [
        format!("{app}.desktop"),
        format!("{}.desktop", app.to_lowercase()),
    ];
    data_folders().iter().find_map(|folder| {
        names
            .iter()
            .find_map(|name| std::fs::read_to_string(folder.join("applications").join(name)).ok())
    })
}

fn icon_name(entry: &str) -> Option<String> {
    let mut lines = entry
        .lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1);
    lines
        .by_ref()
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| {
            line.strip_prefix("Icon=")
                .map(|name| name.trim().to_owned())
        })
        .filter(|name| !name.contains(".."))
}

fn read(path: &Path) -> Option<ColorImage> {
    let file = std::fs::File::open(path).ok()?;
    let mut decoder = png::Decoder::new_with_limits(
        std::io::BufReader::new(file),
        png::Limits { bytes: 16 << 20 },
    );
    decoder.set_transformations(
        png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    let size = [info.width as usize, info.height as usize];
    pixels.truncate(info.buffer_size());
    match info.color_type {
        png::ColorType::Rgba => Some(ColorImage::from_rgba_unmultiplied(size, &pixels)),
        png::ColorType::GrayscaleAlpha => {
            let full: Vec<u8> = pixels
                .as_chunks::<2>()
                .0
                .iter()
                .flat_map(|p| [p[0], p[0], p[0], p[1]])
                .collect();
            Some(ColorImage::from_rgba_unmultiplied(size, &full))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_comes_from_the_right_part_of_the_file() {
        let entry =
            "# note\n[Desktop Entry]\nName=Notes\nIcon=notes\n[Desktop Action New]\nIcon=new\n";
        assert_eq!(icon_name(entry).as_deref(), Some("notes"));
        assert_eq!(
            icon_name("[Desktop Entry]\nName=Notes\n[Desktop Action New]\nIcon=new"),
            None
        );
        assert_eq!(icon_name("Icon=stray"), None);
        assert_eq!(icon_name("[Desktop Entry]\nIcon=../../secret"), None);
    }

    #[test]
    fn a_name_from_an_app_cannot_leave_the_folder() {
        for name in ["", "../../etc/passwd", "/etc/passwd", ".hidden"] {
            assert_eq!(desktop_entry(name), None, "{name}");
        }
    }
}
