//! Icons that apps name in tray items and notifications.
use eframe::egui::{Color32, ColorImage};
use resvg::{tiny_skia, usvg};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

/// Icons are drawn at a few dozen points, so larger art is scaled down.
const EDGE: u32 = 64;
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const SIZES: [&str; 8] = [
    "scalable", "64x64", "48x48", "128x128", "32x32", "24x24", "22x22", "16x16",
];
const CATEGORIES: [&str; 5] = ["apps", "status", "devices", "categories", "actions"];

/// An absolute path, or a name in the app's own icon folder or the hicolor theme.
pub fn themed_icon(name: &str, extra_dir: Option<&Path>) -> Option<ColorImage> {
    if name.is_empty() {
        return None;
    }
    if name.starts_with('/') {
        return load(Path::new(name));
    }
    // A name is never a path or an address.
    if name.contains(['/', ':']) {
        return None;
    }
    let extra = extra_dir.filter(|dir| dir.is_absolute());
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/share")));
    let system =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let roots = extra
        .map(Path::to_path_buf)
        .into_iter()
        .chain(extra.map(|dir| dir.join("hicolor")))
        .chain(
            data.into_iter()
                .chain(std::env::split_paths(&system))
                .map(|dir| dir.join("icons/hicolor")),
        );
    for root in roots {
        let folders = std::iter::once(root.clone()).chain(SIZES.iter().flat_map(|size| {
            CATEGORIES
                .iter()
                .map(|category| root.join(size).join(category))
                .collect::<Vec<_>>()
        }));
        for folder in folders {
            for extension in ["png", "svg"] {
                let path = folder.join(format!("{name}.{extension}"));
                if path.is_file() {
                    return load(&path);
                }
            }
        }
    }
    ["png", "svg"].iter().find_map(|extension| {
        load(&Path::new("/usr/share/pixmaps").join(format!("{name}.{extension}")))
    })
}

/// A PNG, JPEG or SVG file of a sensible size.
pub fn load(path: &Path) -> Option<ColorImage> {
    // Reading a pipe or device could wait for ever.
    if !path
        .metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= MAX_BYTES)
    {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"))
    {
        return svg(&bytes);
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    reader.limits(limits);
    Some(scaled(reader.decode().ok()?.into_rgba8()))
}

/// Shrinks a picture to icon size.
pub fn scaled(mut picture: image::RgbaImage) -> ColorImage {
    let (width, height) = picture.dimensions();
    let edge = width.max(height);
    if edge > EDGE {
        let fit = |side: u32| (side * EDGE / edge).max(1);
        picture = image::imageops::thumbnail(&picture, fit(width), fit(height));
    }
    ColorImage::from_rgba_unmultiplied(
        [picture.width() as usize, picture.height() as usize],
        picture.as_raw(),
    )
}

fn svg(bytes: &[u8]) -> Option<ColorImage> {
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = EDGE as f32 / size.width().max(size.height());
    let width = ((size.width() * scale).round() as u32).clamp(1, EDGE);
    let height = ((size.height() * scale).round() as u32).clamp(1, EDGE);
    let mut pixels = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixels.as_mut(),
    );
    Some(ColorImage::new(
        [width as usize, height as usize],
        pixels
            .pixels()
            .iter()
            .map(|p| Color32::from_rgba_premultiplied(p.red(), p.green(), p.blue(), p.alpha()))
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_not_paths_or_addresses() {
        assert!(themed_icon("", None).is_none());
        assert!(themed_icon("../../etc/passwd", None).is_none());
        assert!(themed_icon("http://example.com/a.png", None).is_none());
        assert!(themed_icon("/dev/zero", None).is_none());
    }

    #[test]
    fn large_pictures_are_scaled_to_icon_size() {
        let image = scaled(image::RgbaImage::new(256, 128));
        assert_eq!(image.size, [64, 32]);
    }
}
