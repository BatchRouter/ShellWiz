//! Firmware and drivers.

use super::*;
use std::{fs, path::PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Firmware {
    pub device: String,
    pub version: String,
}

/// Devices with newer firmware. `None` when this system cannot tell.
pub fn firmware() -> Option<Vec<Firmware>> {
    let arguments = [
        "get-updates",
        "--json",
        "--no-unreported-check",
        "--no-metadata-check",
        "--no-remote-check",
        "--no-authenticate",
    ];
    // It exits with an error when there is nothing newer.
    let printed = match control::run("fwupdmgr", &arguments, READ_LIMIT) {
        Ok(text) | Err(text) => text,
    };
    parse_firmware(&printed)
}

pub(super) fn parse_firmware(printed: &str) -> Option<Vec<Firmware>> {
    let value: serde_json::Value = serde_json::from_str(printed).ok()?;
    let devices = value.get("Devices")?.as_array()?;
    Some(
        devices
            .iter()
            .filter_map(|device| {
                let newest = device.get("Releases")?.as_array()?.first()?;
                Some(Firmware {
                    device: device.get("Name")?.as_str()?.to_owned(),
                    version: newest.get("Version")?.as_str()?.to_owned(),
                })
            })
            .collect(),
    )
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Driver {
    pub package: String,
    pub free: bool,
    pub recommended: bool,
    pub installed: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    /// Those that can be added.
    pub drivers: Vec<Driver>,
    /// The part of the system that runs it now, such as `nvidia`.
    pub uses: Option<String>,
    /// Whether the system has a driver of its own for it.
    pub own: bool,
    /// Its folder in `/sys/devices`.
    place: PathBuf,
}

impl Device {
    /// The added drivers that are there now.
    pub fn added(&self) -> Vec<String> {
        let there = self.drivers.iter().filter(|driver| driver.installed);
        there.map(|driver| driver.package.clone()).collect()
    }
}

/// `None` when this system has no driver finder.
pub fn drivers() -> Option<Vec<Device>> {
    let printed = control::run("ubuntu-drivers", &["devices"], READ_LIMIT).ok()?;
    let mut devices = parse_drivers(&printed);
    for device in &mut devices {
        device.uses = in_use(&device.place);
        for driver in &mut device.drivers {
            driver.installed = installed(&driver.package);
        }
    }
    Some(devices)
}

fn installed(package: &str) -> bool {
    let query = ["-W", "-f=${db:Status-Status}", "--", package];
    control::run("dpkg-query", &query, READ_LIMIT).is_ok_and(|status| status == "installed")
}

pub(super) fn in_use(place: &Path) -> Option<String> {
    let driver = fs::read_link(place.join("driver")).ok()?;
    Some(driver.file_name()?.to_str()?.to_owned())
}

pub(super) fn parse_drivers(printed: &str) -> Vec<Device> {
    let mut devices: Vec<Device> = Vec::new();
    for line in printed.lines() {
        if let Some(place) = line.strip_prefix("== ") {
            let place = place.trim_end_matches([' ', '=']);
            devices.push(Device {
                place: PathBuf::from(place),
                ..Default::default()
            });
            continue;
        }
        let (Some(device), Some((key, value))) = (devices.last_mut(), line.split_once(':')) else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "model" => device.name = value.to_owned(),
            "vendor" if device.name.is_empty() => device.name = value.to_owned(),
            "driver" => {
                let Some((package, about)) = value.split_once(" - ") else {
                    continue;
                };
                let has = |word| about.split_whitespace().any(|w| w == word);
                // A built-in driver is already there and cannot be installed.
                if has("builtin") {
                    device.own = true;
                } else if valid_package(package) {
                    device.drivers.push(Driver {
                        package: package.to_owned(),
                        free: has("free"),
                        recommended: has("recommended"),
                        installed: false,
                    });
                }
            }
            _ => {}
        }
    }
    devices.retain(|device| !device.drivers.is_empty());
    devices
}

/// Debian's rule for package names. Never a leading `-`, which is an option.
pub(super) fn valid_package(name: &str) -> bool {
    name.len() >= 2
        && name.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        // A trailing `-` or `+` means remove or install to `apt-get`.
        && !name.ends_with(['-', '+'])
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"+-.".contains(&b))
}

/// The matching kernel module package, as `ubuntu-drivers list` names it.
pub(super) fn modules_for(listed: &str, package: &str) -> Option<String> {
    let line = listed
        .lines()
        .find_map(|line| line.strip_prefix(package)?.strip_prefix(", ("))?;
    let modules = line
        .strip_prefix("kernel modules provided by ")?
        .strip_suffix(')')?;
    valid_package(modules).then(|| modules.to_owned())
}

/// What `apt-get -s` says it would do.
pub(super) fn parse_plan(printed: &str) -> Vec<Change> {
    printed
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let verb = words.next()?;
            let name = words.next()?;
            // Only an installed package has its old version next, in brackets.
            let old = words.next().is_some_and(|word| word.starts_with('['));
            let kind = match verb {
                "Inst" if old => ChangeKind::Update,
                "Inst" => ChangeKind::Install,
                "Remv" | "Purg" => ChangeKind::Remove,
                _ => return None,
            };
            let after = if verb == "Inst" { '(' } else { '[' };
            let version = line.split_once(after)?.1;
            let version = version.split([' ', ']', ')']).next()?;
            let (name, arch) = name.split_once(':').unwrap_or((name, ""));
            Some(Change {
                kind,
                name: name.to_owned(),
                version: version.to_owned(),
                arch: arch.to_owned(),
            })
        })
        .collect()
}

/// Shows what installing this driver would do, and asks.
pub fn prepare_driver(package: String) {
    start(Place::Drivers, Activity::Preparing, move || {
        if !valid_package(&package) {
            return Err(odd_name());
        }
        let mut packages = vec![package.clone()];
        let listed = control::run("ubuntu-drivers", &["list"], READ_LIMIT).unwrap_or_default();
        packages.extend(modules_for(&listed, &package));
        let changes = driver_plan(&packages)?;
        Ok(Outcome::Ask(Target::Driver(packages), changes))
    });
}

fn odd_name() -> Failure {
    "This driver has a name that cannot be used."
        .to_owned()
        .into()
}

fn driver_plan(packages: &[String]) -> Result<Vec<Change>, Failure> {
    plan(&["install"], packages)
}

/// What `apt-get` would do for these words and packages.
fn plan(what: &[&str], packages: &[String]) -> Result<Vec<Change>, Failure> {
    let mut arguments = vec!["-s"];
    arguments.extend(what);
    arguments.push("--");
    arguments.extend(packages.iter().map(String::as_str));
    let printed =
        control::run("apt-get", &arguments, READ_LIMIT).map_err(|error| tool_failure(&error))?;
    let changes = parse_plan(&printed);
    let listing = read_listing().map_err(Failure::Other)?;
    if let Some(kept) = changes.iter().find(|change| {
        listing
            .held
            .iter()
            .chain(&listing.ignored)
            .any(|u| u.name == change.name)
    }) {
        return Err(Failure::Other(format!(
            "Nothing was changed. This would also change {}, which is held back.",
            kept.name
        )));
    }
    Ok(changes)
}

/// The words for `apt-get`. Nothing is removed unless the person agreed to it.
pub(super) fn driver_arguments<'a>(packages: &'a [String], agreed: &[Change]) -> Vec<&'a str> {
    let mut arguments = vec![APT_GET, "install", "--yes"];
    if !agreed
        .iter()
        .any(|change| change.kind == ChangeKind::Remove)
    {
        arguments.push("--no-remove");
    }
    arguments.push("--");
    arguments.extend(packages.iter().map(String::as_str));
    arguments
}

pub fn install_driver(packages: Vec<String>, agreed: Vec<Change>) {
    start(Place::Drivers, Activity::InstallingDriver, move || {
        if !packages.iter().all(|package| valid_package(package)) {
            return Err(odd_name());
        }
        // The plan may have changed while the question was open.
        let now = driver_plan(&packages)?;
        if !now.iter().all(|change| agreed.contains(change)) {
            return Ok(Outcome::Ask(Target::Driver(packages), now));
        }
        install_with("pkexec", &driver_arguments(&packages, &agreed))?;
        shared().restart = Some(Restart::Computer);
        Ok(Outcome::Done(Some("The driver was installed.")))
    });
}

/// Shows what taking away the added drivers of a device would do, and asks.
pub fn prepare_removal(device: &Device) {
    let (mut packages, own) = (device.added(), device.own);
    start(Place::Drivers, Activity::Preparing, move || {
        let listed = control::run("ubuntu-drivers", &["list"], READ_LIMIT).unwrap_or_default();
        let modules: Vec<_> = packages
            .iter()
            .filter_map(|package| modules_for(&listed, package))
            .collect();
        packages.extend(modules);
        packages.retain(|package| installed(package));
        // The kernel part of a driver came along with it. As long as that is
        // there, the system's own driver stays off.
        let all = plan(&["remove", "--auto-remove"], &packages)?;
        let unrelated = plan(&["autoremove"], &[])?;
        let changes = belonging(all, &unrelated);
        if changes.is_empty() {
            return Err("There is no added driver to take away.".to_owned().into());
        }
        Ok(Outcome::Ask(Target::NoDriver { own }, changes))
    });
}

/// What goes because of a driver, without what nobody needed before either.
pub(super) fn belonging(all: Vec<Change>, unrelated: &[Change]) -> Vec<Change> {
    all.into_iter()
        .filter(|change| !unrelated.contains(change))
        .collect()
}

/// The packages that go, each with its architecture when it is not the usual.
pub(super) fn going(changes: &[Change]) -> Vec<String> {
    let going = changes.iter().filter(|c| c.kind == ChangeKind::Remove);
    going
        .map(|change| match change.arch.as_str() {
            "" => change.name.clone(),
            arch => format!("{}:{arch}", change.name),
        })
        .collect()
}

pub fn remove_drivers(own: bool, agreed: Vec<Change>) {
    start(Place::Drivers, Activity::InstallingDriver, move || {
        let packages = going(&agreed);
        let named = |package: &String| {
            let (name, arch) = package.split_once(':').unwrap_or((package, "any"));
            valid_package(name) && arch.bytes().all(|b| b.is_ascii_alphanumeric())
        };
        if packages.is_empty() || !packages.iter().all(named) {
            return Err(odd_name());
        }
        // The plan may have changed while the question was open.
        let now = plan(&["remove"], &packages)?;
        if !now.iter().all(|change| agreed.contains(change)) {
            return Ok(Outcome::Ask(Target::NoDriver { own }, now));
        }
        let mut arguments = vec![APT_GET, "remove", "--yes", "--"];
        arguments.extend(packages.iter().map(String::as_str));
        install_with("pkexec", &arguments)?;
        shared().restart = Some(Restart::Computer);
        Ok(Outcome::Done(Some("The driver was taken away.")))
    });
}
