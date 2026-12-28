//! The picture of each settings page, in the sidebar and on Home.

/// Its name among our icons.
pub fn of(page: &str) -> &'static str {
    match page {
        "home" => "computer",
        "welcome" => "tips",
        "taskbar" => "widgets",
        "desktop" => "folder-desktop",
        "windows" => "app",
        "multitasking" => "task-manager",
        "themes" => "paint",
        "color" | "window_style" => "personalization",
        "icons" => "folder-pictures",
        "fonts" => "fonts",
        "network" => "wifi",
        "vpn" => "encryption",
        "online" => "internet",
        "firewall" => "firewall",
        "bluetooth" => "bluetooth",
        "sound" => "speaker",
        "display" => "monitor",
        "tablet" => "whiteboard",
        "thunderbolt" => "usb",
        "scanners" => "scanner",
        "printers" => "printer",
        "mouse" => "mouse",
        "keyboard" => "keyboard",
        "gestures" => "laptop",
        "shortcuts" => "power-automate",
        "power" => "battery-charging",
        "clock" => "clock",
        "notifications" => "notifications",
        "language" => "language",
        "access" => "accessibility",
        "apps" => "app",
        "file_kinds" => "file",
        "sources" => "store",
        "accounts" => "user-accounts",
        "passwords" => "key",
        "permissions" => "security",
        "privacy" => "access",
        "lock" => "lock",
        "greeter" => "people",
        "updates" => "update",
        "backup" => "backup",
        "changes" => "journal",
        "storage" => "hard-drive",
        "disks" => "disk-management",
        "boot" => "power",
        "problems" => "diagnostics",
        "hardware" => "device-manager",
        "about" => "desktop-tower",
        _ => "settings",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_page_has_a_picture_that_exists() {
        for page in super::super::ALL {
            let picture = super::of(page.id);
            assert!(page.id == "shell" || picture != "settings", "{}", page.id);
            assert!(wiz_icons::render(picture, 18).is_some(), "{picture}");
        }
    }
}
