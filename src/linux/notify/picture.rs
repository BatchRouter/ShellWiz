//! The pictures of a notification.
use crate::themed_icon::{scaled, themed_icon};
use eframe::egui;
use std::{collections::HashMap, path::PathBuf};
use zbus::zvariant::OwnedValue;

const MAX_IMAGE_EDGE: i32 = 1024;

/// The picture sent with a notification, as data or as a file.
pub fn picture(hints: &mut HashMap<String, OwnedValue>) -> Option<egui::ColorImage> {
    let sent = ["image-data", "image_data", "icon_data"]
        .iter()
        .find_map(|name| image_data(hints.remove(*name)?));
    sent.or_else(|| {
        ["image-path", "image_path"]
            .iter()
            .find_map(|name| named(hints.get(*name)?.downcast_ref::<&str>().ok()?))
    })
}

/// The icon of the app, from the name or file that it gave.
pub fn icon(app_icon: &str, entry: &str) -> Option<egui::ColorImage> {
    named(app_icon).or_else(|| named(entry))
}

/// Only local files are read.
fn named(name: &str) -> Option<egui::ColorImage> {
    match name.strip_prefix("file://") {
        Some(file) => themed_icon(file_path(file)?.to_str()?, None),
        None => themed_icon(name, None),
    }
}

type ImageData = (i32, i32, i32, bool, i32, i32, Vec<u8>);

fn image_data(value: OwnedValue) -> Option<egui::ColorImage> {
    let (width, height, stride, alpha, bits, channels, data) = ImageData::try_from(value).ok()?;
    let side = 1..=MAX_IMAGE_EDGE;
    if bits != 8 || channels != if alpha { 4 } else { 3 } {
        return None;
    }
    if !side.contains(&width) || !side.contains(&height) {
        return None;
    }
    let (width, height, channels) = (width as usize, height as usize, channels as usize);
    let stride = usize::try_from(stride)
        .ok()
        .filter(|&s| s >= width * channels)?;
    let needed = stride
        .checked_mul(height - 1)?
        .checked_add(width * channels)?;
    if data.len() < needed {
        return None;
    }
    let mut rgba = Vec::with_capacity(width * height * 4);
    for row in data.chunks(stride).take(height) {
        for pixel in row[..width * channels].chunks_exact(channels) {
            rgba.extend_from_slice(&pixel[..3]);
            rgba.push(pixel.get(3).copied().unwrap_or(255));
        }
    }
    Some(scaled(image::RgbaImage::from_raw(
        width as u32,
        height as u32,
        rgba,
    )?))
}

/// The path of a `file://` address on this computer.
pub fn file_path(address: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let path = address.strip_prefix("localhost").unwrap_or(address);
    if !path.starts_with('/') {
        return None;
    }
    let mut bytes = Vec::new();
    let mut rest = path.as_bytes();
    while let Some((&first, tail)) = rest.split_first() {
        let escaped = (first == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        match escaped {
            Some(byte) => {
                bytes.push(byte);
                rest = &tail[2..];
            }
            None => {
                bytes.push(first);
                rest = tail;
            }
        }
    }
    Some(std::ffi::OsString::from_vec(bytes).into())
}
