//! Keeps the size, order and stacks picked on the desktop itself, in the file
//! that Settings and the taskbar read as well.
use crate::model::{Appearance, Model};
use serde_json::{Map, Value, json};
use std::{fs, io, path::Path};

const FIELDS: [&str; 3] = ["icon_size", "icon_sort", "icon_stacks"];

pub fn save_view(model: &Model, look: Appearance) -> io::Result<()> {
    let folder = shellwiz::settings_dir().ok_or_else(|| io::Error::other("no settings folder"))?;
    write(&folder, look, || {
        // What the desktop would save itself on its first change.
        let pins: Vec<_> = model
            .pins
            .iter()
            .map(|entry| {
                let kind = format!("{:?}", entry.kind);
                json!({ "label": entry.label, "path": entry.path, "kind": kind })
            })
            .collect();
        json!({ "pins": pins, "theme": model.theme, "appearance": model.appearance })
    })
}

fn write(folder: &Path, look: Appearance, first: impl FnOnce() -> Value) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let file = folder.join("desktop.json");
    // The same lock as every other writer of this file.
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(file.with_extension("lock"))?;
    lock.lock()?;
    let mut saved = match fs::read(&file) {
        // A file nobody can read is left as it is.
        Ok(bytes) => serde_json::from_slice(&bytes)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => first(),
        Err(error) => return Err(error),
    };
    let chosen = serde_json::to_value(look)?;
    let all = saved
        .as_object_mut()
        .ok_or_else(|| io::Error::other("unknown settings"))?
        .entry("appearance")
        .or_insert_with(|| Value::Object(Map::new()));
    for field in FIELDS {
        all[field] = chosen[field].clone();
    }
    let draft = file.with_extension("icons.tmp");
    fs::write(&draft, serde_json::to_vec_pretty(&saved)?)?;
    fs::rename(draft, file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::IconSize;

    #[test]
    fn only_the_choices_of_the_icons_are_changed() {
        let folder = std::env::temp_dir().join(format!("shellwiz-view-{}", std::process::id()));
        let look = Appearance {
            icon_size: IconSize::Large,
            ..Appearance::default()
        };
        write(&folder, look, || json!({ "theme": 2 })).unwrap();
        let file = folder.join("desktop.json");
        fs::write(
            &file,
            r#"{"theme":1,"appearance":{"left":true,"new":5},"other":[1]}"#,
        )
        .unwrap();
        write(&folder, look, || unreachable!()).unwrap();
        let saved: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        assert_eq!(saved["theme"], 1);
        assert_eq!(saved["other"], json!([1]));
        assert_eq!(saved["appearance"]["left"], true);
        assert_eq!(saved["appearance"]["new"], 5);
        assert_eq!(saved["appearance"]["icon_size"], "Large");
        fs::write(&file, "broken").unwrap();
        assert!(write(&folder, look, || unreachable!()).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"broken");
        fs::remove_dir_all(folder).unwrap();
    }
}
