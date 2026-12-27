use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    System::{
        Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
    },
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};
use windows_sys::core::w;

pub fn open(id: &str) -> bool {
    let uri: Vec<u16> = format!("ms-settings:{id}")
        .encode_utf16()
        .chain([0])
        .collect();
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            uri.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    result as isize > 32
}

pub type Links = (&'static str, &'static [(&'static str, &'static str)]);
pub const EXTERNAL: &[Links] = &[
    (
        "Devices",
        &[
            ("Bluetooth", "bluetooth"),
            ("Printers", "printers"),
            ("Sound & input", "sound"),
            ("Display", "display"),
            ("Touchpad", "devices-touchpad"),
        ],
    ),
    (
        "Network",
        &[
            ("Wi-Fi", "network-wifi"),
            ("Ethernet", "network-ethernet"),
            ("VPN", "network-vpn"),
            ("Mobile hotspot", "network-mobilehotspot"),
            ("Proxy", "network-proxy"),
        ],
    ),
    (
        "Apps & notifications",
        &[
            ("Installed apps", "appsfeatures"),
            ("Default apps", "defaultapps"),
            ("Startup apps", "startupapps"),
            ("Notifications", "notifications"),
        ],
    ),
    (
        "Personalization & region",
        &[
            ("Background", "personalization-background"),
            ("Colors", "colors"),
            ("Date & time", "dateandtime"),
            ("Language & region", "regionlanguage"),
        ],
    ),
    (
        "Accounts & protection",
        &[
            ("Your info", "yourinfo"),
            ("Sign-in options", "signinoptions"),
            ("Privacy", "privacy"),
            ("Microphone", "privacy-microphone"),
            ("Location", "privacy-location"),
            ("Windows Security", "windowsdefender"),
            ("Windows Update", "windowsupdate"),
            ("Backup", "backup"),
        ],
    ),
];

fn value(key: &str, name: &str) -> Option<String> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let mut buf = [0u16; 256];
    let mut bytes = std::mem::size_of_val(&buf) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    Some(
        String::from_utf16_lossy(&buf[..(bytes as usize / 2).min(buf.len())])
            .trim_matches('\0')
            .trim()
            .to_owned(),
    )
}

pub fn specs() -> Vec<(&'static str, String)> {
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let mut rows = Vec::new();
    if let Some(cpu) = value(
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    ) {
        rows.push(("Processor", cpu));
    }
    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 {
        rows.push((
            "Usable memory",
            format!("{:.1} GiB", super::gib(mem.ullTotalPhys)),
        ));
    }
    for (name, k) in [
        ("Windows edition", "EditionID"),
        ("Version", "DisplayVersion"),
        ("OS build", "CurrentBuildNumber"),
    ] {
        if let Some(v) = value(key, k) {
            rows.push((name, v));
        }
    }
    rows
}
