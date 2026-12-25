//! One function for each kind of part.
use super::super::ids;
use super::super::report::Item;
use super::{at, edid, entries, text};
use std::path::Path;

struct Lists {
    pci: String,
    usb: String,
}

impl Lists {
    fn read() -> Self {
        let list = |name: &str| {
            ["usr/share/misc", "usr/share/hwdata"]
                .into_iter()
                .map(|folder| text(at(folder).join(name)))
                .find(|list| !list.is_empty())
                .unwrap_or_default()
        };
        Self {
            pci: list("pci.ids"),
            usb: list("usb.ids"),
        }
    }

    /// The name of the thing behind a `device` link, from whichever list fits.
    fn name(&self, device: &Path) -> Option<String> {
        let id =
            |folder: &Path, file: &str| text(folder.join(file)).trim_start_matches("0x").to_owned();
        let vendor = id(device, "vendor");
        if vendor.len() == 4 {
            return ids::name(&self.pci, &vendor, &id(device, "device"));
        }
        // A USB part's link points to one of its interfaces, below the device.
        let real = std::fs::canonicalize(device).ok()?;
        let folder = [real.as_path(), real.parent()?]
            .into_iter()
            .find(|folder| folder.join("idVendor").is_file())?;
        ids::name(&self.usb, &id(folder, "idVendor"), &id(folder, "idProduct"))
            .or_else(|| Some(text(folder.join("product"))).filter(|name| !name.is_empty()))
    }
}

fn driver(device: &Path) -> String {
    std::fs::read_link(device.join("driver"))
        .ok()
        .and_then(|link| Some(link.file_name()?.to_string_lossy().into_owned()))
        .unwrap_or_default()
}

fn item(group: &'static str, name: String, detail: String, driver: String) -> Item {
    Item {
        group,
        name,
        detail,
        driver,
    }
}

/// Firmware often leaves these fields filled with a placeholder.
fn meaningful(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    !value.is_empty()
        && ![
            "to be filled",
            "default string",
            "system product",
            "system manufacturer",
            "o.e.m",
        ]
        .iter()
        .any(|placeholder| lower.contains(placeholder))
}

fn computer(items: &mut Vec<Item>) {
    let dmi = |name: &str| text(at("sys/class/dmi/id").join(name));
    let vendor = dmi("sys_vendor");
    // Lenovo keeps the name people know in the version field.
    let version = dmi("product_version");
    let model = if vendor.eq_ignore_ascii_case("lenovo") && meaningful(&version) {
        version
    } else {
        dmi("product_name")
    };
    if meaningful(&model) {
        let maker = if meaningful(&vendor) && !model.starts_with(&vendor) {
            format!("{vendor} ")
        } else {
            String::new()
        };
        items.push(item(
            "Computer",
            format!("{maker}{model}"),
            String::new(),
            String::new(),
        ));
    }
}

fn processor_and_memory(items: &mut Vec<Item>) {
    let info = text(at("proc/cpuinfo"));
    let cpu = info
        .lines()
        .find_map(|line| line.strip_prefix("model name")?.split_once(':'));
    if let Some((_, name)) = cpu {
        let threads = info
            .lines()
            .filter(|line| line.starts_with("processor"))
            .count();
        let detail = format!("{threads} threads");
        items.push(item(
            "Processor",
            name.trim().to_owned(),
            detail,
            String::new(),
        ));
    }
    let kibibytes = text(at("proc/meminfo")).lines().find_map(|line| {
        line.strip_prefix("MemTotal:")?
            .trim()
            .strip_suffix(" kB")?
            .parse::<u64>()
            .ok()
    });
    if let Some(kibibytes) = kibibytes {
        let name = format!("{:.1} GiB", kibibytes as f64 / 1_048_576.);
        items.push(item("Memory", name, "usable".into(), String::new()));
    }
}

fn graphics(items: &mut Vec<Item>, lists: &Lists) {
    for (name, path) in entries(&at("sys/class/drm")) {
        // Cards are `card0`; their connectors are `card0-HDMI-A-1`.
        if name.starts_with("card") && !name.contains('-') {
            let device = path.join("device");
            let name = lists
                .name(&device)
                .unwrap_or_else(|| "Graphics card".into());
            items.push(item("Graphics", name, String::new(), driver(&device)));
        }
    }
}

fn size(bytes: u64) -> String {
    match bytes {
        0 => String::new(),
        1..1_000_000_000_000 => format!("{:.0} GB", bytes as f64 / 1e9),
        _ => format!("{:.1} TB", bytes as f64 / 1e12),
    }
}

fn drives(items: &mut Vec<Item>, private: &mut Vec<String>) {
    for (name, path) in entries(&at("sys/block")) {
        if ["loop", "ram", "zram", "dm-", "md"]
            .iter()
            .any(|made| name.starts_with(made))
        {
            continue;
        }
        let device = path.join("device");
        let model = text(device.join("model"));
        let model = if model.is_empty() {
            text(device.join("name"))
        } else {
            model
        };
        let sectors = text(path.join("size")).parse::<u64>().unwrap_or(0);
        private.push(text(device.join("serial")));
        let mut driver = driver(&device);
        if driver.is_empty() {
            driver = self::driver(&device.join("device"));
        }
        let model = if model.is_empty() {
            "Drive".into()
        } else {
            model
        };
        items.push(item(
            "Drive",
            model,
            size(sectors.saturating_mul(512)),
            driver,
        ));
    }
}

fn network(items: &mut Vec<Item>, lists: &Lists) {
    for (_, path) in entries(&at("sys/class/net")) {
        let device = path.join("device");
        if !device.exists() {
            continue;
        }
        let wireless = path.join("wireless").exists() || path.join("phy80211").exists();
        let kind = if wireless { "Wi-Fi" } else { "Cable" };
        let name = lists.name(&device).unwrap_or_else(|| "Network card".into());
        items.push(item("Network", name, kind.into(), driver(&device)));
    }
}

fn sound(items: &mut Vec<Item>, lists: &Lists) {
    for (name, path) in entries(&at("sys/class/sound")) {
        if !name.starts_with("card") {
            continue;
        }
        let device = path.join("device");
        let name = lists.name(&device).unwrap_or_else(|| "Sound card".into());
        items.push(item("Sound", name, String::new(), driver(&device)));
    }
}

fn displays(items: &mut Vec<Item>) {
    for screen in edid::connected() {
        items.push(item("Display", screen.name, screen.size, String::new()));
    }
}

fn usb(items: &mut Vec<Item>, lists: &Lists, private: &mut Vec<String>) {
    for (name, path) in entries(&at("sys/bus/usb/devices")) {
        // Interfaces have a colon; `usb1` and class 09 are hubs.
        if name.contains(':') || name.starts_with("usb") || !path.join("idVendor").is_file() {
            continue;
        }
        private.push(text(path.join("serial")));
        if text(path.join("bDeviceClass")) == "09" {
            continue;
        }
        let drivers: Vec<_> = entries(&path)
            .into_iter()
            .filter(|(child, _)| child.starts_with(&format!("{name}:")))
            .map(|(_, child)| driver(&child))
            .filter(|driver| !driver.is_empty())
            .collect();
        let found = lists.name(&path).unwrap_or_else(|| "Unknown device".into());
        let first = drivers.first().cloned().unwrap_or_default();
        items.push(item("USB device", found, String::new(), first));
    }
}

/// The parts, and the serial numbers that were seen on the way.
pub fn read() -> (Vec<Item>, Vec<String>) {
    let lists = Lists::read();
    let mut items = Vec::new();
    let mut private: Vec<String> = [
        "product_serial",
        "board_serial",
        "chassis_serial",
        "product_uuid",
    ]
    .into_iter()
    .map(|name| text(at("sys/class/dmi/id").join(name)))
    .collect();
    computer(&mut items);
    processor_and_memory(&mut items);
    graphics(&mut items, &lists);
    drives(&mut items, &mut private);
    network(&mut items, &lists);
    sound(&mut items, &lists);
    displays(&mut items);
    usb(&mut items, &lists, &mut private);
    (items, private)
}
