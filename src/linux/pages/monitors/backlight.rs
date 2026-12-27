//! Brightness where no desktop service offers it. The kernel says how bright a
//! light is, and the login service changes it for the person at the computer.
use super::Light;
use crate::control;
use std::{
    fs,
    path::{Path, PathBuf},
};

const LOGIN: &str = "org.freedesktop.login1";

struct Lamp {
    /// What the kernel calls this kind of light.
    kind: &'static str,
    name: String,
    now: u32,
    most: u32,
}

fn number(file: &Path) -> Option<u32> {
    fs::read_to_string(file).ok()?.trim().parse().ok()
}

fn root() -> PathBuf {
    cfg!(debug_assertions)
        .then(|| std::env::var_os("SHELLWIZ_HW_ROOT"))
        .flatten()
        .map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

fn find(root: &Path, light: Light) -> Option<Lamp> {
    let kind = match light {
        Light::Screen => "backlight",
        Light::Keyboard => "leds",
    };
    let folder = root.join("sys/class").join(kind);
    let names = fs::read_dir(&folder).ok()?.flatten();
    let mut names: Vec<_> = names
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| light == Light::Screen || name.ends_with("kbd_backlight"))
        .collect();
    // The kernel's advice for a screen with several: what the computer's own
    // firmware offers knows best.
    names.sort_by_cached_key(|name| {
        let source = fs::read_to_string(folder.join(name).join("type")).unwrap_or_default();
        let order = ["firmware", "platform", "raw"];
        let place = order.iter().position(|known| source.trim() == *known);
        (place.unwrap_or(order.len()), name.clone())
    });
    names.into_iter().find_map(|name| {
        let lamp = folder.join(&name);
        Some(Lamp {
            kind,
            now: number(&lamp.join("brightness"))?,
            most: number(&lamp.join("max_brightness")).filter(|&most| most > 0)?,
            name,
        })
    })
}

/// Percent.
pub fn read(light: Light) -> Option<u8> {
    let lamp = find(&root(), light)?;
    Some(percent(lamp.now, lamp.most))
}

fn percent(now: u32, most: u32) -> u8 {
    let part = u64::from(now) * 100 + u64::from(most) / 2;
    (part / u64::from(most)).min(100) as u8
}

/// At its lowest a screen can still be read.
fn level(light: Light, percent: u8, most: u32) -> u32 {
    let least = u32::from(light == Light::Screen);
    let part = u64::from(percent.min(100)) * u64::from(most) + 50;
    ((part / 100) as u32).max(least)
}

pub fn set(light: Light, percent: u8) -> Result<(), String> {
    let lamp = find(&root(), light).ok_or("This light cannot be set.")?;
    let bus = control::system_bus().map_err(|error| error.to_string())?;
    bus.call_method(
        Some(LOGIN),
        "/org/freedesktop/login1/session/auto",
        Some("org.freedesktop.login1.Session"),
        "SetBrightness",
        &(
            lamp.kind,
            lamp.name.as_str(),
            level(light, percent, lamp.most),
        ),
    )
    .map(drop)
    .map_err(|error| control::refused(&error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_light_is_found_and_counted_in_percent() {
        let root = std::env::temp_dir().join(format!("lights-{}", std::process::id()));
        let lamp = |kind: &str, name: &str, source: &str, now: &str| {
            let folder = root.join("sys/class").join(kind).join(name);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("type"), source).unwrap();
            fs::write(folder.join("brightness"), now).unwrap();
            fs::write(folder.join("max_brightness"), "200\n").unwrap();
        };
        assert!(find(&root, Light::Screen).is_none());
        lamp("backlight", "a_raw", "raw\n", "10\n");
        lamp("backlight", "firmware", "firmware\n", "100\n");
        lamp("leds", "input3::capslock", "", "0");
        assert!(find(&root, Light::Keyboard).is_none());
        lamp("leds", "tpacpi::kbd_backlight", "", "200");
        let screen = find(&root, Light::Screen).unwrap();
        assert_eq!((screen.name.as_str(), screen.now), ("firmware", 100));
        assert_eq!(percent(screen.now, screen.most), 50);
        let keys = find(&root, Light::Keyboard).unwrap();
        assert_eq!(
            (keys.kind, keys.name.as_str()),
            ("leds", "tpacpi::kbd_backlight")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_screen_never_goes_black() {
        assert_eq!(level(Light::Screen, 0, 937), 1);
        assert_eq!(level(Light::Keyboard, 0, 2), 0);
        assert_eq!(level(Light::Screen, 50, 200), 100);
        for value in 0..=100 {
            assert_eq!(percent(level(Light::Keyboard, value, 1000), 1000), value);
        }
    }
}
