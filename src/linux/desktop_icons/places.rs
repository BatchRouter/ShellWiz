//! Where the person put the icons, in `desktop-icons.json`.
use serde_json::{Map, Value, json};
use std::{collections::HashMap, fs, path::PathBuf};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Saved {
    /// The connector of the display, such as `eDP-1`. Empty is the main one,
    /// which is what older files mean.
    pub display: String,
    pub cell: (u16, u16),
}

fn positions_file() -> Option<PathBuf> {
    shellwiz::settings_dir().map(|folder| folder.join("desktop-icons.json"))
}

pub fn positions() -> HashMap<String, Saved> {
    positions_file()
        .and_then(|file| fs::read(file).ok())
        .map(|bytes| read(&bytes))
        .unwrap_or_default()
}

pub fn save_positions(cells: &HashMap<String, Saved>) -> std::io::Result<()> {
    let file = positions_file().ok_or_else(|| std::io::Error::other("no settings folder"))?;
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let draft = file.with_extension("json.new");
    fs::write(&draft, write(cells))?;
    fs::rename(draft, file)
}

/// `[column, row]`, or the same with the display it is on. Every entry is read
/// on its own, so that one broken entry does not cost the others.
fn read(bytes: &[u8]) -> HashMap<String, Saved> {
    let entries: Map<String, Value> = serde_json::from_slice(bytes).unwrap_or_default();
    entries
        .into_iter()
        .filter_map(|(key, value)| {
            let display = value.get("display").and_then(Value::as_str);
            let cell = value.get("cell").unwrap_or(&value).clone();
            let saved = Saved {
                display: display.unwrap_or_default().to_owned(),
                cell: serde_json::from_value(cell).ok()?,
            };
            Some((key, saved))
        })
        .collect()
}

fn write(cells: &HashMap<String, Saved>) -> Vec<u8> {
    let entries: Map<String, Value> = cells
        .iter()
        .map(|(key, saved)| {
            let value = if saved.display.is_empty() {
                json!(saved.cell)
            } else {
                json!({ "display": saved.display, "cell": saved.cell })
            };
            (key.clone(), value)
        })
        .collect();
    Value::Object(entries).to_string().into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_places_still_load_and_new_ones_come_back() {
        let found = read(br#"{"a":[1,2],"b":{"display":"HDMI-1","cell":[0,3]},"c":"x"}"#);
        let saved = |display: &str, cell| Saved {
            display: display.into(),
            cell,
        };
        assert_eq!(found.len(), 2);
        assert_eq!(found["a"], saved("", (1, 2)));
        assert_eq!(found["b"], saved("HDMI-1", (0, 3)));
        assert_eq!(read(&write(&found)), found);
        assert!(read(b"not json").is_empty());
    }
}
