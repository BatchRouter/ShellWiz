//! The table of settings pages, and the numbers that open them.
use wiz_ui::settings::SettingsPage;

/// Messages between our processes that open a settings page.
#[cfg(target_os = "linux")]
const PAGE_CODES: usize = 1000;

#[cfg(target_os = "linux")]
fn page_ids() -> impl Iterator<Item = &'static str> {
    GROUPS
        .iter()
        .flat_map(|(_, pages)| *pages)
        .map(|page| page.id)
}

#[cfg(target_os = "linux")]
pub fn page_code(id: &str) -> Option<usize> {
    let index = page_ids().position(|page| page == id)?;
    Some(PAGE_CODES + index)
}

#[cfg(target_os = "linux")]
pub fn page_of_code(code: usize) -> Option<&'static str> {
    page_ids().nth(code.checked_sub(PAGE_CODES)?)
}

pub(super) const GROUPS: &[(&str, &[SettingsPage<'static>])] = &[
    (
        "",
        &[SettingsPage {
            id: "home",
            title: "Home",
            keywords: &["overview general"],
        }],
    ),
    (
        "Connections",
        &[
            SettingsPage {
                id: "network",
                title: "Network",
                keywords: &[
                    "wifi wi-fi wireless ethernet internet connection ip address adapter signal lan connect",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "bluetooth",
                title: "Bluetooth",
                keywords: &[
                    "wireless headphones headset mouse keyboard phone pair connect device battery",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "vpn",
                title: "VPN & proxy",
                keywords: &[
                    "virtual private network wireguard openvpn tunnel proxy server privacy",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "firewall",
                title: "Firewall",
                keywords: &["security protection incoming ports rules allow block"],
            },
        ],
    ),
    (
        "Devices",
        &[
            SettingsPage {
                id: "display",
                title: "Display",
                keywords: &[
                    "screen monitors resolution refresh scaling layout night light warm brightness rotate mirror projector",
                ],
            },
            SettingsPage {
                id: "sound",
                title: "Sound",
                keywords: &[
                    "audio mixer volume microphone input applications devices speakers output headphones mute",
                ],
            },
            SettingsPage {
                id: "mouse",
                title: if cfg!(windows) {
                    "Mouse"
                } else {
                    "Mouse & touchpad"
                },
                keywords: &[
                    "pointer speed cursor wheel scroll buttons primary left right touchpad tap click",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "gestures",
                title: "Gestures",
                keywords: &["touchpad touchscreen fingers swipe pinch tap"],
            },
            SettingsPage {
                id: "keyboard",
                title: "Keyboard",
                keywords: &[
                    "typing layout language input key repeat delay speed caret cursor blink",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "printers",
                title: "Printers",
                keywords: &["print scanner queue paper default"],
            },
        ],
    ),
    (
        "Appearance",
        &[
            SettingsPage {
                id: "themes",
                title: "Themes",
                keywords: &[
                    "colors colours palette appearance accent animations movement motion effects smooth apps default blue sky mint teal moss amber coral rose gold",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "fonts",
                title: "Fonts",
                keywords: &["text size scaling letters smoothing hinting monospace"],
            },
            SettingsPage {
                id: "desktop",
                title: "Desktop",
                keywords: &[
                    "wallpaper background picture photo tide dusk glacier clock widget storage folders shortcuts",
                ],
            },
            SettingsPage {
                id: "taskbar",
                title: "Taskbar",
                keywords: &[
                    "start alignment left center tiles spark icon wiz pinned apps search box hidden",
                ],
            },
            SettingsPage {
                id: "icons",
                title: "Icons",
                keywords: &[
                    "taskbar appearance sunset native defaults files folders start applications icons",
                ],
            },
        ],
    ),
    (
        "Apps",
        &[
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "apps",
                title: "Apps",
                keywords: &[
                    "default browser mail video music photos startup autostart sign-in installed programs uninstall remove",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "notifications",
                title: "Notifications",
                keywords: &["do not disturb pop-ups banners alerts messages sounds"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "multitasking",
                title: "Windows & workspaces",
                keywords: &[
                    "title bar buttons snap tiling focus alt tab switcher corners hot effects animations placement",
                ],
            },
            SettingsPage {
                id: "shortcuts",
                title: "Shortcuts",
                keywords: &[
                    "keyboard hotkey shortcut keywiz searchwiz file results index window snap layout suggestions",
                ],
            },
        ],
    ),
    (
        "Personal",
        &[
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "accounts",
                title: "Accounts",
                keywords: &["user name picture password administrator sign-in login family add"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "lock",
                title: "Lock screen",
                keywords: &["screen saver password privacy timeout away"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "greeter",
                title: "Sign-in screen",
                keywords: &["login greeter background user list automatic"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "privacy",
                title: "Privacy",
                keywords: &["recent files history forget internet check"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "language",
                title: "Language & region",
                keywords: &["locale formats country currency units translation"],
            },
            SettingsPage {
                id: "clock",
                title: "Date & time",
                keywords: &[
                    "clock taskbar time zone timezone city format 12 24 hours date automatic internet ntp",
                ],
            },
            SettingsPage {
                id: "access",
                title: "Accessibility",
                keywords: &[
                    "visual effects vision animation font smoothing text cursor motion notification duration caret",
                ],
            },
        ],
    ),
    (
        "System",
        &[
            SettingsPage {
                id: "power",
                title: "Power & sleep",
                keywords: &[
                    "screen off battery timeout energy idle plugged in monitor plan lid button hibernate shut down dim",
                ],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "updates",
                title: "Updates",
                keywords: &["upgrade security software firmware drivers nvidia version"],
            },
            SettingsPage {
                id: "storage",
                title: "Storage",
                keywords: &["disk space drives filesystem free capacity files"],
            },
            #[cfg(target_os = "linux")]
            SettingsPage {
                id: "backup",
                title: "Backup",
                keywords: &["restore snapshot timeshift recovery copy"],
            },
            SettingsPage {
                id: "shell",
                title: if cfg!(windows) {
                    "Windows shell"
                } else {
                    "Desktop shell"
                },
                keywords: &[
                    "replacement explorer overlay taskbar startup sign-in login policy recovery restore",
                ],
            },
            SettingsPage {
                id: "windows",
                title: if cfg!(windows) {
                    "Windows settings"
                } else {
                    "More tools"
                },
                #[cfg(not(windows))]
                keywords: &[
                    "app store software sources drivers disks usage snapshot color profile tablet thunderbolt online accounts",
                ],
                #[cfg(windows)]
                keywords: &[
                    "advanced bluetooth devices printers audio microphone sound input apps default startup notifications privacy security update account time language region vpn proxy wifi hotspot backup",
                ],
            },
            SettingsPage {
                id: "about",
                title: "About this PC",
                keywords: &[
                    "system processor cpu memory ram version build hardware specifications",
                ],
            },
        ],
    ),
];
