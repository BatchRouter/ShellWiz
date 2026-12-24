//! System pages that open in the desktop's own settings, and the About page's facts.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::control::{self, Desktop};

pub type Links = (&'static str, Vec<(&'static str, &'static str)>);

/// One page and the program that shows it. The first one installed wins.
struct Page {
    group: &'static str,
    name: &'static str,
    id: &'static str,
    commands: &'static [&'static [&'static str]],
}

macro_rules! pages {
    ($($group:literal { $($name:literal $id:literal [$($command:expr),+])+ })+) => {
        &[$($(Page { group: $group, name: $name, id: $id, commands: &[$(&$command),+] },)+)+]
    };
}

const CINNAMON: &[Page] = pages! {
    "Devices" {
        "Bluetooth" "bluetooth" [["blueman-manager"], ["blueberry"]]
        "Printers" "printers" [["system-config-printer"]]
        "Sound" "sound" [["cinnamon-settings", "sound"]]
        "Display" "display" [["cinnamon-settings", "display"]]
        "Mouse & touchpad" "mouse" [["cinnamon-settings", "mouse"]]
        "Keyboard" "keyboard" [["cinnamon-settings", "keyboard"]]
    }
    "Network" {
        "Network" "network" [["cinnamon-settings", "network"]]
        "Connections" "connections" [["nm-connection-editor"]]
        "Firewall" "firewall" [["gufw"]]
    }
    "Apps & notifications" {
        "Software" "apps" [["mintinstall"], ["gnome-software"]]
        "Updates" "updates" [["mintupdate"]]
        "Default apps" "defaultapps" [["cinnamon-settings", "default"]]
        "Startup apps" "startupapps" [["cinnamon-settings", "startup"]]
        "Notifications" "notifications" [["cinnamon-settings", "notifications"]]
    }
    "Personalization & region" {
        "Background" "background" [["cinnamon-settings", "backgrounds"]]
        "Themes" "themes" [["cinnamon-settings", "themes"]]
        "Date & time" "dateandtime" [["cinnamon-settings", "calendar"]]
        "Languages" "languages" [["mintlocale"]]
    }
    "Accounts & protection" {
        "Your account" "account" [["cinnamon-settings", "user"]]
        "Users & groups" "users" [["cinnamon-settings-users"]]
        "Lock screen" "lockscreen" [["cinnamon-settings", "screensaver"]]
        "Privacy" "privacy" [["cinnamon-settings", "privacy"]]
        "Drivers" "drivers" [["mintdrivers"], ["cinnamon-driver-manager"]]
        "Backup" "backup" [["mintbackup"], ["timeshift-launcher"]]
        "Disk usage" "storagesense" [["baobab"], ["gnome-disks"]]
    }
};

const GNOME: &[Page] = pages! {
    "Devices" {
        "Bluetooth" "bluetooth" [["gnome-control-center", "bluetooth"]]
        "Printers" "printers" [["gnome-control-center", "printers"]]
        "Sound" "sound" [["gnome-control-center", "sound"]]
        "Display" "display" [["gnome-control-center", "display"]]
        "Mouse & touchpad" "mouse" [["gnome-control-center", "mouse"]]
        "Keyboard" "keyboard" [["gnome-control-center", "keyboard"]]
    }
    "Network" {
        "Wi-Fi" "wifi" [["gnome-control-center", "wifi"]]
        "Network" "network" [["gnome-control-center", "network"]]
    }
    "Apps & notifications" {
        "Apps" "apps" [["gnome-control-center", "applications"]]
        "Software & updates" "updates" [["gnome-software"], ["update-manager"]]
        "Notifications" "notifications" [["gnome-control-center", "notifications"]]
    }
    "Personalization & region" {
        "Background" "background" [["gnome-control-center", "background"]]
        "Date & time" "dateandtime" [["gnome-control-center", "datetime"]]
        "Region & language" "languages" [["gnome-control-center", "region"]]
    }
    "Accounts & protection" {
        "Users" "users" [["gnome-control-center", "user-accounts"]]
        "Privacy" "privacy" [["gnome-control-center", "privacy"]]
        "System" "system" [["gnome-control-center", "system"]]
        "Disk usage" "storagesense" [["baobab"], ["gnome-disks"]]
    }
};

const KDE: &[Page] = pages! {
    "Devices" {
        "Bluetooth" "bluetooth" [["systemsettings", "kcm_bluetooth"], ["systemsettings5", "kcm_bluetooth"]]
        "Printers" "printers" [["systemsettings", "kcm_printer_manager"], ["systemsettings5", "kcm_printer_manager"]]
        "Sound" "sound" [["systemsettings", "kcm_pulseaudio"], ["systemsettings5", "kcm_pulseaudio"]]
        "Display" "display" [["systemsettings", "kcm_kscreen"], ["systemsettings5", "kcm_kscreen"]]
        "Mouse" "mouse" [["systemsettings", "kcm_mouse"], ["systemsettings5", "kcm_mouse"]]
        "Keyboard" "keyboard" [["systemsettings", "kcm_keyboard"], ["systemsettings5", "kcm_keyboard"]]
    }
    "Network" {
        "Network" "network" [["systemsettings", "kcm_networkmanagement"], ["systemsettings5", "kcm_networkmanagement"]]
    }
    "Apps & notifications" {
        "Default apps" "defaultapps" [["systemsettings", "kcm_componentchooser"], ["systemsettings5", "kcm_componentchooser"]]
        "Startup apps" "startupapps" [["systemsettings", "kcm_autostart"], ["systemsettings5", "kcm_autostart"]]
        "Notifications" "notifications" [["systemsettings", "kcm_notifications"], ["systemsettings5", "kcm_notifications"]]
        "Updates" "updates" [["plasma-discover", "--mode", "update"]]
    }
    "Personalization & region" {
        "Wallpaper" "background" [["systemsettings", "kcm_wallpaper"]]
        "Colors" "themes" [["systemsettings", "kcm_colors"], ["systemsettings5", "kcm_colors"]]
        "Date & time" "dateandtime" [["systemsettings", "kcm_clock"], ["systemsettings5", "kcm_clock"]]
        "Region & language" "languages" [["systemsettings", "kcm_regionandlang"], ["systemsettings5", "kcm_formats"]]
    }
    "Accounts & protection" {
        "Users" "users" [["systemsettings", "kcm_users"], ["systemsettings5", "kcm_users"]]
        "Screen locking" "lockscreen" [["systemsettings", "kcm_screenlocker"], ["systemsettings5", "kcm_screenlocker"]]
        "Disk usage" "storagesense" [["filelight"], ["partitionmanager"]]
    }
};

fn table(desktop: Desktop) -> &'static [Page] {
    match desktop {
        Desktop::Cinnamon => CINNAMON,
        Desktop::Gnome => GNOME,
        Desktop::Kde => KDE,
        Desktop::Other => &[],
    }
}

/// The file that proves a settings program has the page it is asked for.
fn page_file(command: &[&str]) -> Option<String> {
    match command {
        // The network page comes from the control center, not a Python module.
        ["cinnamon-settings", "network"] => None,
        ["cinnamon-settings", module] => {
            Some(format!("cinnamon/cinnamon-settings/modules/cs_{module}.py"))
        }
        ["gnome-control-center", panel] => {
            Some(format!("applications/gnome-{panel}-panel.desktop"))
        }
        ["systemsettings" | "systemsettings5", module] => {
            Some(format!("applications/{module}.desktop"))
        }
        _ => None,
    }
}

fn installed(command: &[&str], programs: &[PathBuf], data: &[PathBuf]) -> bool {
    let found = |folders: &[PathBuf], name: &str| folders.iter().any(|f| f.join(name).is_file());
    found(programs, command[0]) && page_file(command).is_none_or(|file| found(data, &file))
}

fn folders(variable: &str, fallback: &str) -> Vec<PathBuf> {
    let value = std::env::var_os(variable)
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| fallback.into());
    std::env::split_paths(&value).collect()
}

/// The pages of this desktop whose program is installed, with that program.
fn available() -> &'static [(&'static Page, &'static [&'static str])] {
    static FOUND: OnceLock<Vec<(&Page, &[&str])>> = OnceLock::new();
    FOUND.get_or_init(|| {
        let programs = folders("PATH", "/usr/bin:/bin");
        let data = folders("XDG_DATA_DIRS", "/usr/local/share:/usr/share");
        table(control::desktop())
            .iter()
            .filter_map(|page| {
                let command = page
                    .commands
                    .iter()
                    .find(|command| installed(command, &programs, &data))?;
                Some((page, *command))
            })
            .collect()
    })
}

pub fn external() -> &'static [Links] {
    static GROUPS: OnceLock<Vec<Links>> = OnceLock::new();
    GROUPS.get_or_init(|| {
        let mut groups = Vec::<Links>::new();
        for (page, _) in available() {
            if groups.last().is_none_or(|(group, _)| *group != page.group) {
                groups.push((page.group, Vec::new()));
            }
            if let Some((_, links)) = groups.last_mut() {
                links.push((page.name, page.id));
            }
        }
        groups
    })
}

pub fn has_page(id: &str) -> bool {
    available().iter().any(|(page, _)| page.id == id)
}

pub fn open(id: &str) -> bool {
    let Some((_, command)) = available().iter().find(|(page, _)| page.id == id) else {
        return false;
    };
    let child = Command::new(command[0])
        .args(&command[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    // Collect the exit status, or a closed window stays a zombie process.
    std::thread::spawn(move || child.wait());
    true
}

fn read(path: impl AsRef<Path>) -> String {
    std::fs::read_to_string(path)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

/// A value from `/etc/os-release`, without its quotes.
fn release_value<'a>(release: &'a str, key: &str) -> Option<&'a str> {
    release
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .map(|value| value.trim().trim_matches(['"', '\'']))
        .filter(|value| !value.is_empty())
}

fn processor(cpuinfo: &str) -> Option<&str> {
    cpuinfo
        .lines()
        .find_map(|line| line.strip_prefix("model name")?.split_once(':'))
        .map(|(_, name)| name.trim())
}

/// Total memory in bytes.
fn memory(meminfo: &str) -> Option<u64> {
    let line = meminfo
        .lines()
        .find_map(|line| line.strip_prefix("MemTotal:"))?;
    let kibibytes: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kibibytes * 1024)
}

/// Looks a PCI device up in the `pci.ids` list: vendors at the margin,
/// their devices indented by one tab.
fn pci_name(ids: &str, vendor: &str, device: &str) -> Option<String> {
    let mut lines = ids.lines();
    let maker = lines.find_map(|line| line.strip_prefix(vendor)?.strip_prefix("  "))?;
    let model = lines
        .take_while(|line| line.starts_with('\t') || line.starts_with('#'))
        .find_map(|line| {
            line.strip_prefix('\t')?
                .strip_prefix(device)?
                .strip_prefix("  ")
        })?;
    // The marketing name is in brackets when the list has one.
    let model = model
        .split_once('[')
        .and_then(|(_, rest)| rest.split_once(']'))
        .map_or(model, |(name, _)| name);
    let maker = maker.split([' ', ',']).next().unwrap_or(maker);
    Some(format!("{maker} {model}"))
}

fn graphics() -> Vec<String> {
    let ids = ["/usr/share/misc/pci.ids", "/usr/share/hwdata/pci.ids"]
        .into_iter()
        .map(read)
        .find(|ids| !ids.is_empty())
        .unwrap_or_default();
    let mut cards = std::fs::read_dir("/sys/class/drm")
        .into_iter()
        .flatten()
        .flatten()
        // Cards are `card0`; their connectors are `card0-HDMI-A-1`.
        .filter(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with("card") && !name.contains('-')
        })
        .map(|entry| entry.path().join("device"))
        .collect::<Vec<_>>();
    cards.sort();
    cards
        .iter()
        .filter_map(|card| {
            let id = |name: &str| read(card.join(name)).trim_start_matches("0x").to_owned();
            pci_name(&ids, &id("vendor"), &id("device")).or_else(|| {
                // Boards without PCI, such as ARM ones, still name their driver.
                release_value(&read(card.join("uevent")), "DRIVER").map(str::to_owned)
            })
        })
        .collect()
}

/// Firmware often leaves these fields filled with a placeholder.
fn meaningful(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    !value.is_empty()
        && ![
            "to be filled",
            "default string",
            "system product name",
            "system manufacturer",
            "system version",
            "not applicable",
            "not specified",
            "o.e.m",
        ]
        .iter()
        .any(|placeholder| lower.contains(placeholder))
        && lower != "none"
}

fn computer(vendor: &str, product: &str, version: &str) -> Option<String> {
    // Lenovo keeps the name people know in the version field.
    let model = if vendor.eq_ignore_ascii_case("lenovo") && meaningful(version) {
        version
    } else {
        product
    };
    if !meaningful(model) {
        return None;
    }
    let mut vendor = vendor
        .split([' ', ','])
        .next()
        .unwrap_or_default()
        .to_owned();
    // Longer names in capitals are words, not initials.
    if vendor.len() > 4 && vendor.chars().all(|c| c.is_ascii_uppercase()) {
        vendor[1..].make_ascii_lowercase();
    }
    Some(
        if !meaningful(&vendor) || model.to_lowercase().starts_with(&vendor.to_lowercase()) {
            model.to_owned()
        } else {
            format!("{vendor} {model}")
        },
    )
}

pub fn specs() -> Vec<(&'static str, String)> {
    let mut rows = Vec::new();
    let dmi = |name: &str| read(Path::new("/sys/class/dmi/id").join(name));
    if let Some(model) = computer(
        &dmi("sys_vendor"),
        &dmi("product_name"),
        &dmi("product_version"),
    ) {
        rows.push(("Computer", model));
    }
    if let Some(cpu) = processor(&read("/proc/cpuinfo")) {
        rows.push(("Processor", cpu.to_owned()));
    }
    if let Some(bytes) = memory(&read("/proc/meminfo")) {
        rows.push(("Usable memory", format!("{:.1} GiB", super::gib(bytes))));
    }
    for card in graphics() {
        rows.push(("Graphics", card));
    }
    let mut release = read("/etc/os-release");
    if release.is_empty() {
        release = read("/usr/lib/os-release");
    }
    if let Some(name) = release_value(&release, "PRETTY_NAME") {
        rows.push(("Operating system", name.to_owned()));
    }
    let kernel = read("/proc/sys/kernel/osrelease");
    if !kernel.is_empty() {
        rows.push(("Linux kernel", kernel));
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let desktop = desktop.rsplit(':').next().unwrap_or_default();
    if !desktop.is_empty() {
        let session = if control::wayland() { "Wayland" } else { "X11" };
        rows.push((
            "Desktop",
            format!("{} on {session}", desktop.trim_start_matches("X-")),
        ));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_facts_are_read_from_system_text() {
        let release = "NAME=Test\nPRETTY_NAME=\"Test Linux 1\"\nID=test\n";
        assert_eq!(release_value(release, "PRETTY_NAME"), Some("Test Linux 1"));
        assert_eq!(release_value(release, "VERSION"), None);
        assert_eq!(
            processor("processor\t: 0\nmodel name\t: Example CPU @ 2 GHz\n"),
            Some("Example CPU @ 2 GHz")
        );
        assert_eq!(memory("MemTotal:    1048576 kB\n"), Some(1 << 30));
    }

    #[test]
    fn graphics_names_come_from_the_pci_list() {
        let ids = "1111  Other Maker\n\t0002  Wrong\n2222  Acme Corporation\n\
                   # a comment\n\t0001  Old\n\t0002  Chip [Graphics 9]\n\t\t2222 0002  Sub\n\
                   3333  Next\n\t0003  Elsewhere\n";
        assert_eq!(
            pci_name(ids, "2222", "0002"),
            Some("Acme Graphics 9".into())
        );
        assert_eq!(pci_name(ids, "2222", "0001"), Some("Acme Old".into()));
        assert_eq!(pci_name(ids, "2222", "0003"), None);
    }

    #[test]
    fn computer_model_skips_firmware_placeholders() {
        assert_eq!(
            computer("LENOVO", "20XX000000", "ThinkPad T0"),
            Some("Lenovo ThinkPad T0".into())
        );
        assert_eq!(
            computer("Acme Inc.", "Acme Book 3", ""),
            Some("Acme Book 3".into())
        );
        assert_eq!(
            computer("System manufacturer", "System Product Name", ""),
            None
        );
    }

    #[test]
    fn each_group_of_pages_is_listed_together_and_ids_are_unique() {
        for desktop in [Desktop::Cinnamon, Desktop::Gnome, Desktop::Kde] {
            let pages = table(desktop);
            let mut ids = pages.iter().map(|page| page.id).collect::<Vec<_>>();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), pages.len());
            let mut groups = pages.iter().map(|page| page.group).collect::<Vec<_>>();
            groups.dedup();
            assert_eq!(groups.len(), 5);
        }
        assert!(table(Desktop::Other).is_empty());
        assert_eq!(
            page_file(&["cinnamon-settings", "sound"]).as_deref(),
            Some("cinnamon/cinnamon-settings/modules/cs_sound.py")
        );
        assert_eq!(page_file(&["gufw"]), None);
    }
}
