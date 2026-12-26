//! A look as one file that can go to another computer, with its picture in it.
//! Such a file is somebody else's data. Nothing in it names a place on this
//! computer, and only known options are taken from it.
use super::{behind::Behind, store::Saved};
use crate::{
    control,
    desktop_picture::{Mode, Own},
    wallpapers::Kind,
    widgets::photos,
};
use base64::{Engine, prelude::BASE64_STANDARD};
use image::codecs::jpeg::JpegEncoder;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const VERSION: u64 = 1;
const ENDING: &str = "look";
/// No display of today needs more.
const LARGEST_PICTURE: (u32, u32) = (3840, 2160);
const LARGEST_FILE: u64 = 48 * 1024 * 1024;
const FOREIGN: &str = "This is not a file with a look.";

/// False when the person changed their mind.
pub fn save_as(look: &Saved) -> Result<bool, String> {
    let name: String = look
        .name
        .chars()
        .map(|c| if "/\\:".contains(c) { '-' } else { c })
        .collect();
    let picked = Command::new("zenity")
        .args(["--file-selection", "--save", "--confirm-overwrite"])
        .arg("--title=Save this look")
        .arg(format!("--filename={name}.{ENDING}"))
        .arg(format!("--file-filter=Looks | *.{ENDING}"))
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| "No window for choosing files is installed.".to_owned())?;
    let path = String::from_utf8_lossy(&picked.stdout);
    let path = path.trim_end_matches('\n');
    if !picked.status.success() || path.is_empty() {
        return Ok(false);
    }
    let text = compose(look)?;
    control::save_file(Path::new(path), &text)
        .map_err(|_| "The file could not be written.".to_owned())?;
    Ok(true)
}

/// The text of the file. A folder of pictures, or one for each display, stays
/// on this computer.
pub fn compose(look: &Saved) -> Result<String, String> {
    let mut all = look.json();
    all.insert("version".into(), json!(VERSION));
    if let Some(behind) = look.behind.as_ref().filter(|_| look.options.own_picture) {
        match (behind.own.mode, &behind.picture) {
            (Mode::Color, _) => {
                all.insert("color".into(), json!(behind.own.color));
            }
            // The name is enough: every computer draws it itself.
            (Mode::Ours, _) => {
                all.insert("ours".into(), json!(behind.own.ours.name()));
            }
            (Mode::System, Some(path)) => {
                let picture = photos::open(path).ok_or("The picture could not be read.")?;
                all.insert("picture".into(), json!(pack(&picture)?));
                all.insert("fit".into(), json!(behind.fit));
            }
            _ => {}
        }
    }
    Ok(format!("{:#}\n", Value::Object(all)))
}

/// Written anew, so nothing goes along that a camera noted in the file, such as
/// where a photo was taken.
fn pack(picture: &image::DynamicImage) -> Result<String, String> {
    let (width, height) = LARGEST_PICTURE;
    let small = if picture.width() > width || picture.height() > height {
        &picture.resize(width, height, image::imageops::FilterType::Triangle)
    } else {
        picture
    };
    let mut bytes = Vec::new();
    small
        .to_rgb8()
        .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, 90))
        .map_err(|_| "The picture could not be packed.")?;
    Ok(BASE64_STANDARD.encode(bytes))
}

/// `None` when the person changed their mind.
pub fn open() -> Result<Option<Saved>, String> {
    let patterns = [&*format!("*.{ENDING}")];
    let Some(path) = control::pick_file("Choose a look", "Looks", &patterns)? else {
        return Ok(None);
    };
    let unreadable = |_| "The file could not be read.".to_owned();
    // A pipe or a device would never end.
    if !std::fs::metadata(&path).map_err(unreadable)?.is_file() {
        return Err(FOREIGN.into());
    }
    let mut text = Vec::new();
    File::open(&path)
        .and_then(|file| file.take(LARGEST_FILE + 1).read_to_end(&mut text))
        .map_err(unreadable)?;
    if text.len() as u64 > LARGEST_FILE {
        return Err("The file is too large.".into());
    }
    let pictures = shellwiz::catalog::places()
        .into_iter()
        .find(|place| place.label == "Pictures")
        .map(|place| place.path);
    unpack(&text, pictures).map(Some)
}

/// The look in a file. Its picture goes into `pictures`.
fn unpack(text: &[u8], pictures: Option<PathBuf>) -> Result<Saved, String> {
    let all: Value = serde_json::from_slice(text).map_err(|_| FOREIGN)?;
    match all.get("version").and_then(Value::as_u64) {
        Some(VERSION) => {}
        Some(newer) if newer > VERSION => {
            return Err("This look comes from a newer version.".into());
        }
        _ => return Err(FOREIGN.into()),
    }
    let mut look = Saved::read(&all).ok_or(FOREIGN)?;
    if !look.options.own_picture {
        return Ok(look);
    }
    let color = all.get("color").cloned();
    if let Some(color) = color.and_then(|color| serde_json::from_value(color).ok()) {
        look.behind = Some(Behind {
            own: Own {
                mode: Mode::Color,
                color,
                ..Own::default()
            },
            picture: None,
            fit: String::new(),
        });
    } else if let Some(name) = all.get("ours").and_then(Value::as_str) {
        look.behind = Some(Behind {
            own: Own {
                mode: Mode::Ours,
                ours: Kind::read(name),
                ..Own::default()
            },
            picture: None,
            fit: String::new(),
        });
    } else if let Some(packed) = all.get("picture").and_then(Value::as_str) {
        let broken = "The picture in this look is broken.";
        let bytes = BASE64_STANDARD.decode(packed).map_err(|_| broken)?;
        // Only what is a picture is ever written to the disk.
        let kind = image::guess_format(&bytes).ok();
        if kind != Some(image::ImageFormat::Jpeg) || photos::read(Cursor::new(&bytes)).is_none() {
            return Err(broken.into());
        }
        let folder = pictures.ok_or("There is no folder for pictures.")?;
        let name: String = look
            .name
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { ' ' })
            .collect();
        let name = match name.trim() {
            "" => "Look",
            name => name,
        };
        let wanted = folder.join(format!("{name}.jpg"));
        let fit = all.get("fit").and_then(Value::as_str).unwrap_or("zoom");
        look.behind = Some(Behind {
            own: Own::default(),
            picture: Some(crate::shots::save::write_new(&wanted, &bytes)?),
            fit: fit.to_owned(),
        });
    }
    Ok(look)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(folder: &Path) -> Saved {
        let picture = folder.join("forest.png");
        image::RgbImage::from_pixel(64, 40, image::Rgb([20, 120, 60]))
            .save(&picture)
            .unwrap();
        let mut look = Saved::read(&json!({
            "name": "Up/../North", "options": {"left": true, "own_picture": true},
        }))
        .unwrap();
        look.behind = Some(Behind {
            own: Own::default(),
            picture: Some(picture),
            fit: "scaled".into(),
        });
        look
    }

    #[test]
    fn a_look_travels_with_its_picture_and_without_places() {
        let folder = std::env::temp_dir().join(format!("shellwiz-look-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let sent = compose(&look(&folder)).unwrap();
        assert!(!sent.contains("forest") && !sent.contains(folder.to_str().unwrap()));
        let pictures = folder.join("Pictures");
        let got = unpack(sent.as_bytes(), Some(pictures.clone())).unwrap();
        assert!(got.options.left);
        let behind = got.behind.unwrap();
        assert_eq!(behind.fit, "scaled");
        let path = behind.picture.unwrap();
        assert_eq!(path, pictures.join("Up    North.jpg"));
        let color = image::open(&path).unwrap().to_rgb8()[(30, 20)];
        assert!(color[1] > 110 && color[0] < 40, "{color:?}");
        // The same again does not replace the first picture.
        let again = unpack(sent.as_bytes(), Some(pictures.clone())).unwrap();
        let second = again.behind.unwrap().picture.unwrap();
        assert_eq!(second, pictures.join("Up    North (2).jpg"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_picture_of_ours_travels_as_its_name() {
        let mut look =
            Saved::read(&json!({"name": "Sea", "options": {"own_picture": true}})).unwrap();
        let own = Own {
            mode: Mode::Ours,
            ours: Kind::Lake,
            ..Own::default()
        };
        look.behind = Some(Behind {
            own,
            picture: None,
            fit: String::new(),
        });
        let sent = compose(&look).unwrap();
        assert!(sent.contains("\"ours\": \"Lake\"") && sent.len() < 4_000);
        let got = unpack(sent.as_bytes(), None).unwrap().behind.unwrap();
        assert_eq!((got.own.mode, got.own.ours), (Mode::Ours, Kind::Lake));
    }

    #[test]
    fn a_place_in_a_strange_file_is_not_followed() {
        let text = json!({
            "version": 1, "options": {"own_picture": true}, "picture": "/etc/passwd",
            "behind": {"mode": "folder", "folder": "/etc"}, "folder": "/etc",
        });
        let text = text.to_string();
        assert!(unpack(text.as_bytes(), None).is_err());
        let text = text.replace("\"picture\":\"/etc/passwd\",", "");
        assert!(unpack(text.as_bytes(), None).unwrap().behind.is_none());
        for text in ["", "{}", "[1]", r#"{"version":2,"options":{}}"#] {
            assert!(unpack(text.as_bytes(), None).is_err(), "{text}");
        }
    }
}
