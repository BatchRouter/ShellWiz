//! The displays that are connected, as they name themselves.
use super::{at, entries, text};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screen {
    pub name: String,
    pub size: String,
    /// Maker, product and serial number as the desktop's settings write them.
    pub id: [String; 3],
}

/// Name and settings id from the description a display sends.
fn read(edid: &[u8]) -> Option<(Option<String>, [String; 3])> {
    if edid.len() < 128 || edid[..8] != [0, 255, 255, 255, 255, 255, 255, 0] {
        return None;
    }
    // Three letters of five bits each.
    let code = u16::from_be_bytes([edid[8], edid[9]]);
    let maker: String = [10, 5, 0]
        .map(|shift| char::from(b'@' + ((code >> shift) & 31) as u8))
        .iter()
        .collect();
    let descriptor = |kind: u8| {
        edid[54..126]
            .chunks(18)
            .find(|block| block[..3] == [0, 0, 0] && block[3] == kind)
            .map(|block| {
                let text = block[5..].split(|&byte| byte == b'\n').next();
                String::from_utf8_lossy(text.unwrap_or_default())
                    .trim()
                    .to_owned()
            })
            .filter(|text| !text.is_empty())
    };
    let name = descriptor(0xfc);
    let product = name
        .clone()
        .unwrap_or_else(|| format!("0x{:04x}", u16::from_le_bytes([edid[10], edid[11]])));
    let serial = descriptor(0xff).unwrap_or_else(|| {
        let number = u32::from_le_bytes([edid[12], edid[13], edid[14], edid[15]]);
        format!("0x{number:08x}")
    });
    Some((name, [maker, product, serial]))
}

pub fn connected() -> Vec<Screen> {
    let mut screens = Vec::new();
    for (name, path) in entries(&at("sys/class/drm")) {
        let Some((_, port)) = name.split_once('-') else {
            continue;
        };
        if text(path.join("status")) != "connected" {
            continue;
        }
        let found = std::fs::read(path.join("edid"))
            .ok()
            .and_then(|edid| read(&edid));
        let built_in = port.starts_with("eDP") || port.starts_with("LVDS");
        let (name, id) = found.unwrap_or_default();
        let name = match name {
            _ if built_in => "Built-in display".to_owned(),
            Some(name) => name,
            None => "Display".to_owned(),
        };
        let modes = text(path.join("modes"));
        screens.push(Screen {
            name,
            size: modes.lines().next().unwrap_or_default().to_owned(),
            id,
        });
    }
    screens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_names_itself() {
        let mut edid = vec![0u8; 128];
        edid[1..7].fill(255);
        edid[8..10].copy_from_slice(&[0x04, 0x6d]); // ACM
        edid[12] = 7;
        edid[57] = 0xfc;
        edid[59..66].copy_from_slice(b"View 5\n");
        let (name, id) = read(&edid).unwrap();
        assert_eq!(name.as_deref(), Some("View 5"));
        assert_eq!(id, ["ACM", "View 5", "0x00000007"]);
        assert_eq!(read(&edid[..60]), None);
        assert_eq!(read(&[0; 128]), None);
    }
}
