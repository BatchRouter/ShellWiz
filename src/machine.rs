//! Device overview and a short list of system pages that still need Windows.
use crate::{displays, native};
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, vec2};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    System::{
        Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
        SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
    },
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};
use windows_sys::core::w;
use wiz_ui::{Icon, fonts, icons, settings::settings_card};

#[derive(Default)]
pub struct Machine {
    display: crate::display_controls::DisplayControls,
    overview: Option<Result<Vec<displays::Display>, String>>,
    overview_checked: Option<std::time::Instant>,
    drives: Option<Vec<native::Disk>>,
    about: Option<Specs>,
    error: Option<&'static str>,
}

const TILES: &[(&str, &str, &str, &str)] = &[
    ("taskbar", "Taskbar", "Start, pins and search", "widgets"),
    ("themes", "Themes", "Shared Wiz colors", "paint"),
    ("network", "Network", "Wi-Fi and Ethernet", "wifi"),
    ("sound", "Audio mixer", "Outputs and app volume", "speaker"),
    (
        "display",
        "Display",
        "Resolution and refresh rate",
        "monitor",
    ),
    (
        "power",
        "Power & sleep",
        "Screen and sleep timers",
        "battery-charging",
    ),
    ("mouse", "Mouse", "Pointer, buttons and wheel", "mouse"),
    ("keyboard", "Keyboard", "Key repeat and delay", "keyboard"),
    (
        "access",
        "Accessibility",
        "Text and visual effects",
        "accessibility",
    ),
    (
        "storage",
        "Storage",
        "Drive space and folders",
        "hard-drive",
    ),
    ("shell", "Windows shell", "Startup and recovery", "settings"),
    (
        "about",
        "About this PC",
        "Hardware and software",
        "desktop-tower",
    ),
];

pub fn home(ui: &mut Ui) -> Option<&'static str> {
    let c = wiz_ui::palette(ui.ctx());
    let mut go = None;
    let cols = if ui.available_width() >= 588. { 2 } else { 1 };
    let width =
        (ui.available_width() - ui.spacing().item_spacing.x * (cols - 1) as f32) / cols as f32;
    for row in TILES.chunks(cols) {
        ui.horizontal(|ui| {
            for &(id, title, sub, icon) in row {
                let (r, response) = ui.allocate_exact_size(vec2(width, 75.), Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        true,
                        format!("Open {title}"),
                    )
                });
                let p = ui.painter();
                let focus = response.has_focus();
                p.rect(
                    r,
                    10,
                    if response.hovered() || focus {
                        c.hover
                    } else {
                        c.surface
                    },
                    egui::Stroke::new(1.0_f32, if focus { c.accent } else { c.line }),
                    egui::StrokeKind::Inside,
                );
                let center = r.left_center() + vec2(34., 0.);
                crate::sunset::paint(p, Rect::from_center_size(center, Vec2::splat(35.)), icon);
                let glyph =
                    Rect::from_center_size(r.right_center() - vec2(19., 0.), Vec2::splat(15.));
                icons::paint(p, glyph, Icon::ChevronRight, c.muted, c.muted);
                let p = p.with_clip_rect(Rect::from_min_max(
                    r.min,
                    glyph.left_bottom() + vec2(-4., 26.),
                ));
                p.text(
                    center + vec2(30., -11.),
                    Align2::LEFT_CENTER,
                    title,
                    fonts::font(ui.ctx(), 15., fonts::HEADING),
                    c.text,
                );
                p.text(
                    center + vec2(30., 11.),
                    Align2::LEFT_CENTER,
                    sub,
                    fonts::font(ui.ctx(), 12.5, fonts::REGULAR),
                    c.muted,
                );
                if response.clicked() {
                    go = Some(id);
                }
            }
        });
        ui.add_space(3.);
    }
    go
}

impl Machine {
    pub fn show(&mut self, ui: &mut Ui, page: &str) {
        match page {
            "display" => self.screen(ui),
            "storage" => self.storage(ui),
            "about" => self.about.get_or_insert_with(Specs::read).show(ui),
            "windows" => self.handoffs(ui),
            _ => {}
        }
        if let Some(message) = self.error {
            ui.label(message);
        }
    }

    fn screen(&mut self, ui: &mut Ui) {
        settings_card(ui, "Connected displays", None, |ui| {
            if ui.button("Refresh displays").clicked() {
                self.overview = None;
            }
            if self
                .overview_checked
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(2))
            {
                self.overview_checked = Some(std::time::Instant::now());
                self.overview = None;
            }
            match self.overview.get_or_insert_with(displays::all) {
                Ok(displays) if !displays.is_empty() => {
                    let c = wiz_ui::palette(ui.ctx());
                    let (r, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 154.), Sense::hover());
                    let boxes = displays
                        .iter()
                        .map(|d| {
                            let b = d.bounds;
                            Rect::from_min_max(
                                egui::pos2(b.left as f32, b.top as f32),
                                egui::pos2(b.right as f32, b.bottom as f32),
                            )
                        })
                        .collect::<Vec<_>>();
                    for (n, rect) in fit_boxes(&boxes, r.shrink(8.)).into_iter().enumerate() {
                        let primary = displays[n].primary;
                        let p = ui.painter();
                        p.rect(
                            rect,
                            7,
                            if primary { c.active } else { c.bg },
                            egui::Stroke::new(1.0_f32, if primary { c.accent } else { c.line }),
                            egui::StrokeKind::Inside,
                        );
                        p.text(
                            rect.center(),
                            Align2::CENTER_CENTER,
                            crate::display_controls::display_number(&displays[n].device)
                                .unwrap_or(n as u32 + 1)
                                .to_string(),
                            fonts::font(ui.ctx(), 19., fonts::HEADING),
                            c.text,
                        );
                    }
                    for (i, d) in displays.iter().enumerate() {
                        let b = d.bounds;
                        ui.label(format!(
                            "{}    {} × {}    ·    {}%{}",
                            crate::display_controls::display_number(&d.device)
                                .unwrap_or(i as u32 + 1),
                            b.right - b.left,
                            b.bottom - b.top,
                            (d.dpi * 100 + 48) / 96,
                            if d.primary {
                                "    ·    Main display"
                            } else {
                                ""
                            }
                        ));
                    }
                }
                Ok(_) => {
                    ui.label("No displays found.");
                }
                Err(message) => {
                    ui.label(message.as_str());
                }
            }
        });
        self.display.show(ui);
        if ui.button("Open Windows display settings").clicked() {
            self.open("display");
        }
    }
    fn storage(&mut self, ui: &mut Ui) {
        if ui.button("Refresh drive space").clicked() {
            self.drives = None;
        }
        let drives = self.drives.get_or_insert_with(native::disks);
        if drives.is_empty() {
            ui.label("No fixed drives available.");
        }
        for disk in drives.iter() {
            let used = disk.total.saturating_sub(disk.free);
            let progress = used as f32 / disk.total as f32;
            settings_card(ui, &format!("Local disk ({}:)", disk.letter), None, |ui| {
                ui.add(
                    egui::ProgressBar::new(progress)
                        .desired_width(ui.available_width())
                        .desired_height(7.),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "{:.1} GiB free of {:.1} GiB",
                        gib(disk.free),
                        gib(disk.total)
                    ));
                    if ui.button("Open in FileWiz").clicked() {
                        self.error = crate::launch_files(std::path::Path::new(&format!(
                            "{}:\\",
                            disk.letter
                        )))
                        .err()
                        .map(|_| "Could not open FileWiz.");
                    }
                });
            });
        }
        if ui.button("Open Windows storage settings").clicked() {
            self.open("storagesense");
        }
    }

    fn open(&mut self, id: &'static str) {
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
        self.error = ((result as isize) <= 32).then_some("Could not open this Windows page.");
    }

    fn handoffs(&mut self, ui: &mut Ui) {
        ui.label("These controls still open in Windows Settings.");
        for (group, links) in EXTERNAL {
            settings_card(ui, group, None, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for &(name, uri) in *links {
                        if ui.button(name).clicked() {
                            self.open(uri);
                        }
                    }
                });
            });
        }
    }
}

fn fit_boxes(boxes: &[Rect], bounds: Rect) -> Vec<Rect> {
    let all = boxes.iter().copied().fold(Rect::NOTHING, Rect::union);
    let scale = (bounds.width() / all.width()).min(bounds.height() / all.height());
    boxes
        .iter()
        .map(|b| {
            Rect::from_center_size(
                bounds.center() + (b.center() - all.center()) * scale,
                b.size() * scale,
            )
            .shrink(2.)
        })
        .collect()
}

fn gib(bytes: u64) -> f64 {
    bytes as f64 / 1_073_741_824.
}
type Links = (&'static str, &'static [(&'static str, &'static str)]);
const EXTERNAL: &[Links] = &[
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
struct Specs {
    rows: Vec<(&'static str, String)>,
}
impl Specs {
    fn read() -> Self {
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
            rows.push(("Usable memory", format!("{:.1} GiB", gib(mem.ullTotalPhys))));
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
        rows.push(("ShellWiz", env!("CARGO_PKG_VERSION").to_owned()));
        Self { rows }
    }
    fn show(&self, ui: &mut Ui) {
        settings_card(ui, "Specifications", None, |ui| {
            for (name, v) in &self.rows {
                ui.horizontal_wrapped(|ui| {
                    ui.weak(*name);
                    ui.label(v);
                });
            }
            if ui.button("Copy specifications").clicked() {
                ui.ctx().copy_text(
                    self.rows
                        .iter()
                        .map(|(n, v)| format!("{n}  {v}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_includes_negative_and_portrait_displays() {
        let area = Rect::from_min_size(egui::Pos2::ZERO, vec2(360., 140.));
        let monitors = [
            Rect::from_min_size(egui::pos2(-1080., -220.), vec2(1080., 1900.)),
            Rect::from_min_size(egui::Pos2::ZERO, vec2(1920., 1080.)),
        ];
        let fitted = fit_boxes(&monitors, area);
        assert!(fitted.iter().all(|r| area.contains_rect(*r)));
        assert!(fitted[0].right() < fitted[1].left());
        assert!(fitted[0].height() > fitted[1].height());
    }
}
