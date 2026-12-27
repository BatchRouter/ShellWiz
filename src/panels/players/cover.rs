//! Cover pictures. Only files on this computer are read, never the internet.
use eframe::egui::ColorImage;
use std::fs::File;
use std::io::{Cursor, Read};
use std::path::PathBuf;

const LARGEST: u64 = 8 * 1024 * 1024;
/// Twice the size it is drawn at, for sharp screens.
const SIDE: u32 = 80;

/// The file behind a `file://` address.
fn local(address: &str) -> Option<PathBuf> {
    let rest = address.strip_prefix("file://")?;
    let path = rest.strip_prefix("localhost").unwrap_or(rest);
    if !path.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.bytes();
    while let Some(byte) = rest.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }
        let digit = |byte: Option<u8>| char::from(byte?).to_digit(16);
        bytes.push((digit(rest.next())? * 16 + digit(rest.next())?) as u8);
    }
    // Windows writes the drive as `/C:/`.
    let mut text = String::from_utf8(bytes).ok()?;
    if cfg!(windows) && text.as_bytes().get(2) == Some(&b':') {
        text.remove(0);
    }
    Some(text.into())
}

/// The picture inside a `data:` address, which some players send instead of a
/// file.
fn inside(address: &str) -> Option<Vec<u8>> {
    let (about, text) = address.strip_prefix("data:image/")?.split_once(',')?;
    if !about.ends_with(";base64") || text.len() as u64 > LARGEST {
        return None;
    }
    let mut bytes = Vec::with_capacity(text.len() * 3 / 4);
    let (mut held, mut bits) = (0_u32, 0);
    for letter in text.bytes().take_while(|&letter| letter != b'=') {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        held = (held << 6 | u32::from(value)) & 0xffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((held >> bits) as u8);
        }
    }
    Some(bytes)
}

fn file(address: &str) -> Option<Vec<u8>> {
    let path = local(address)?;
    // Opening something that is not a file, such as a pipe, could wait forever.
    if !std::fs::metadata(&path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(LARGEST + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= LARGEST).then_some(bytes)
}

pub fn load(address: &str) -> Option<ColorImage> {
    sized(address, SIDE)
}

/// Cut to a square with this many pixels on a side.
pub fn sized(address: &str, side: u32) -> Option<ColorImage> {
    let bytes = inside(address).or_else(|| file(address))?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let small = reader
        .decode()
        .ok()?
        .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
        .to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [side as usize; 2],
        small.as_raw(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_on_this_computer_are_covers() {
        assert_eq!(
            local("file:///tmp/a%20b.png"),
            Some(PathBuf::from("/tmp/a b.png"))
        );
        assert_eq!(local("file://localhost/x"), Some(PathBuf::from("/x")));
        assert_eq!(local("https://example.test/a.png"), None);
        assert_eq!(local("file://otherhost/a.png"), None);
        assert_eq!(local("/a.png"), None);
        assert_eq!(local("file:///a%zz"), None);
    }

    #[test]
    fn a_picture_inside_the_address_is_read() {
        assert_eq!(inside("data:image/png;base64,aGVqIQ==").unwrap(), b"hej!");
        assert_eq!(inside("data:image/png;base64,a b"), None);
        assert_eq!(inside("data:image/png,raw"), None);
        assert_eq!(inside("data:text/plain;base64,aGVq"), None);
        assert_eq!(inside("https://example.test/a.png"), None);
    }

    #[test]
    fn a_picture_is_read_and_a_huge_or_broken_file_is_not() {
        let folder = std::env::temp_dir().join(format!("covers-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let address = |name: &str| {
            let path = folder.join(name).display().to_string().replace('\\', "/");
            format!("file:///{}", path.trim_start_matches('/'))
        };
        image::RgbaImage::new(300, 200)
            .save(folder.join("good.png"))
            .unwrap();
        assert_eq!(load(&address("good.png")).unwrap().size, [80, 80]);
        std::fs::write(folder.join("broken.png"), "no picture").unwrap();
        assert!(load(&address("broken.png")).is_none());
        File::create(folder.join("huge.png"))
            .unwrap()
            .set_len(LARGEST + 1)
            .unwrap();
        assert!(load(&address("huge.png")).is_none());
        assert!(load(&address("missing.png")).is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
