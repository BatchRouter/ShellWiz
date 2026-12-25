//! The color service of the system, colord.
use super::super::hardware::bus::{self, text, value};
use super::{Change, Colors, Device, Profile, profile};
use crate::control::{self, Properties};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use zbus::blocking::Connection;
use zbus::zvariant::{Fd, ObjectPath, OwnedObjectPath};

const SERVICE: &str = "org.freedesktop.ColorManager";
const ROOT: &str = "/org/freedesktop/ColorManager";
const DEVICE: &str = "org.freedesktop.ColorManager.Device";
const PROFILE: &str = "org.freedesktop.ColorManager.Profile";
const UNREADABLE: &str = "The color profiles cannot be read on this computer.";
const UNCHANGED: &str = "The system did not change the color profile.";

static CHANGES: bus::Changes = bus::Changes::new();

pub fn watch() {
    CHANGES.watch(SERVICE);
}

pub fn changes() -> u64 {
    CHANGES.count()
}

pub fn present() -> bool {
    bus::offered(SERVICE)
}

fn list(bus: &Connection, method: &str) -> zbus::Result<Vec<OwnedObjectPath>> {
    bus.call_method(Some(SERVICE), ROOT, Some(SERVICE), method, &())?
        .body()
        .deserialize()
}

fn properties(bus: &Connection, path: &str, interface: &str) -> zbus::Result<Properties> {
    control::properties(bus, SERVICE, path, interface)
}

fn device(path: &str, values: &Properties) -> Option<Device> {
    let kind = text(values, "Kind");
    if kind != "display" && kind != "printer" {
        return None;
    }
    let embedded = value(values, "Embedded").unwrap_or(false);
    let mut name = format!("{} {}", text(values, "Vendor"), text(values, "Model"));
    if embedded && kind == "display" {
        name = "Built-in display".into();
    }
    let profiles: Vec<OwnedObjectPath> = value::<zbus::zvariant::Array>(values, "Profiles")
        .and_then(|array| array.try_into().ok())
        .unwrap_or_default();
    Some(Device {
        path: path.to_owned(),
        name: Some(name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Unnamed device".into()),
        printer: kind == "printer",
        colorspace: text(values, "Colorspace"),
        profiles: profiles.iter().map(|path| path.to_string()).collect(),
    })
}

fn all() -> zbus::Result<Colors> {
    let bus = control::system_bus()?;
    let mut colors = Colors::default();
    for path in list(&bus, "GetDevices")? {
        // One that went away in between is left out.
        if let Ok(values) = properties(&bus, &path, DEVICE) {
            colors.devices.extend(device(&path, &values));
        }
    }
    for path in list(&bus, "GetProfiles")? {
        let Ok(values) = properties(&bus, &path, PROFILE) else {
            continue;
        };
        let mut title = text(&values, "Title");
        if title.is_empty() {
            let file = PathBuf::from(text(&values, "Filename"));
            title = file.file_stem().map_or_else(
                || "Unnamed profile".into(),
                |name| name.to_string_lossy().into_owned(),
            );
        }
        colors.profiles.push(Profile {
            path: path.to_string(),
            title,
            colorspace: text(&values, "Colorspace"),
            kind: text(&values, "Kind"),
        });
    }
    colors
        .profiles
        .sort_by_key(|profile| profile.title.to_lowercase());
    Ok(colors)
}

pub fn read() -> Result<Colors, String> {
    all().map_err(|_| UNREADABLE.to_owned())
}

fn object(path: &str) -> zbus::Result<ObjectPath<'_>> {
    Ok(ObjectPath::try_from(path)?)
}

fn call(bus: &Connection, device: &str, method: &str, profile: &str) -> zbus::Result<()> {
    bus.call_method(
        Some(SERVICE),
        device,
        Some(DEVICE),
        method,
        &(object(profile)?,),
    )
    .map(drop)
}

fn use_profile(bus: &Connection, device: &str, profile: &str) -> zbus::Result<()> {
    let has = properties(bus, device, DEVICE).map(|values| {
        value::<zbus::zvariant::Array>(&values, "Profiles")
            .and_then(|array| Vec::<OwnedObjectPath>::try_from(array).ok())
            .unwrap_or_default()
            .iter()
            .any(|path| path.as_str() == profile)
    })?;
    if !has {
        bus.call_method(
            Some(SERVICE),
            device,
            Some(DEVICE),
            "AddProfile",
            &("hard", object(profile)?),
        )?;
    }
    call(bus, device, "MakeProfileDefault", profile)
}

/// Where the person's own profiles are kept.
fn folder() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))
        .map(|data| data.join("icc"))
}

/// Copies the file next to the other profiles without writing over one.
fn keep(from: &Path, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let folder = folder().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(&folder)?;
    let name = from
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let ending = from
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    for number in 1..100 {
        let file = match number {
            1 => format!("{name}.{ending}"),
            _ => format!("{name} {number}.{ending}"),
        };
        let path = folder.join(file);
        match std::fs::read(&path) {
            Ok(old) if old == bytes => return Ok(path),
            Ok(_) => continue,
            Err(_) => {
                std::fs::write(&path, bytes)?;
                return Ok(path);
            }
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// The service's object for a file. The desktop may add it by itself.
fn profile_of(bus: &Connection, path: &Path, bytes: &[u8]) -> zbus::Result<OwnedObjectPath> {
    let name = path.to_string_lossy();
    let find = || -> zbus::Result<OwnedObjectPath> {
        bus.call_method(
            Some(SERVICE),
            ROOT,
            Some(SERVICE),
            "FindProfileByFilename",
            &(&*name,),
        )?
        .body()
        .deserialize()
    };
    for _ in 0..5 {
        if let Ok(found) = find() {
            return Ok(found);
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    let mut hash = std::hash::DefaultHasher::new();
    std::hash::Hash::hash(bytes, &mut hash);
    let id = format!("icc-{:016x}", std::hash::Hasher::finish(&hash));
    let file = std::fs::File::open(path).map_err(|error| zbus::Error::InputOutput(error.into()))?;
    let values = HashMap::from([("Filename", &*name)]);
    bus.call_method(
        Some(SERVICE),
        ROOT,
        Some(SERVICE),
        "CreateProfileWithFd",
        &(id, "temp", Fd::from(&file), values),
    )?
    .body()
    .deserialize()
}

fn add(device: &Device) -> Result<(), String> {
    let patterns = ["*.icc", "*.icm", "*.ICC", "*.ICM"];
    let Some(path) = control::pick_file("Choose a color profile", "Color profiles", &patterns)?
    else {
        return Ok(());
    };
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|file| file.take(profile::MOST_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|_| "That file cannot be read.".to_owned())?;
    profile::check(&bytes, bytes.len() as u64, device.printer)?;
    let kept = keep(&path, &bytes).map_err(|_| "The file could not be saved.".to_owned())?;
    control::asking_bus()
        .and_then(|bus| {
            let found = profile_of(&bus, &kept, &bytes)?;
            use_profile(&bus, &device.path, &found)
        })
        .map_err(|_| UNCHANGED.to_owned())
}

pub fn run(change: Change) -> Result<(), String> {
    let done = match change {
        Change::AddFile(device) => return add(&device),
        Change::Use(device, profile) => {
            control::asking_bus().and_then(|bus| use_profile(&bus, &device, &profile))
        }
        Change::Remove(device, profile) => {
            control::asking_bus().and_then(|bus| call(&bus, &device, "RemoveProfile", &profile))
        }
    };
    done.map_err(|_| UNCHANGED.to_owned())
}
