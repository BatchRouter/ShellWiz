//! Device overview and a short list of system pages that open outside ShellWiz.
use crate::{displays, native};
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, vec2};
use wiz_ui::{Icon, fonts, icons, settings::settings_card};

#[cfg_attr(target_os = "linux", path = "linux/machine.rs")]
mod native_pages;
#[cfg(windows)]
pub use native_pages::open as open_page;

/// Windows has every page. A Linux desktop has the ones it installed.
#[cfg(windows)]
fn external() -> &'static [native_pages::Links] {
    native_pages::EXTERNAL
}
#[cfg(windows)]
fn has_page(_id: &str) -> bool {
    true
}
#[cfg(target_os = "linux")]
use native_pages::{external, has_page};

/// Whether something is left that has no page here yet.
#[cfg(target_os = "linux")]
pub fn more_tools() -> bool {
    !external().is_empty()
}

#[derive(Default)]
pub struct Machine {
    display: crate::display_controls::DisplayControls,
    overview: Option<Result<Vec<displays::Display>, String>>,
    overview_checked: Option<std::time::Instant>,
    drives: Option<Vec<native::Disk>>,
    about: Option<Specs>,
    error: Option<&'static str>,
}

const TILES: &[(&str, &str, &str)] = &[
    ("taskbar", "Taskbar", "Start, pins and search"),
    ("themes", "Themes", "Colors, icons and animations"),
    ("network", "Network", "Wi-Fi and Ethernet"),
    ("bluetooth", "Bluetooth", "Devices and pairing"),
    ("sound", "Sound", "Devices and app volume"),
    ("display", "Display", "Resolution and refresh rate"),
    ("power", "Power & sleep", "Screen and sleep timers"),
    ("clock", "Date & time", "Clock, format and time zone"),
    ("mouse", "Mouse", "Pointer, buttons and wheel"),
    ("keyboard", "Keyboard", "Key repeat and delay"),
    ("printers", "Printers", "Printers and print jobs"),
    ("apps", "Apps", "Installed, startup and default"),
    ("accounts", "Accounts", "Name, picture and other accounts"),
    (
        "language",
        "Language & region",
        "Display language and formats",
    ),
    ("access", "Accessibility", "Text and visual effects"),
    ("updates", "Updates", "Waiting updates and history"),
    ("storage", "Storage", "Drive space and folders"),
    (
        "shell",
        if cfg!(windows) {
            "Windows shell"
        } else {
            "Desktop shell"
        },
        "Startup and recovery",
    ),
    ("about", "About this PC", "Hardware and software"),
];

pub fn home(ui: &mut Ui) -> Option<&'static str> {
    let c = wiz_ui::palette(ui.ctx());
    let borders = wiz_ui::theme::settings_borders(ui.ctx());
    let mut go = None;
    let cols = if ui.available_width() >= 588. { 2 } else { 1 };
    let width =
        (ui.available_width() - ui.spacing().item_spacing.x * (cols - 1) as f32) / cols as f32;
    // Not every system has every page.
    let tiles: Vec<_> = TILES
        .iter()
        .filter(|tile| crate::pages::known(tile.0).is_some())
        .collect();
    for row in tiles.chunks(cols) {
        ui.horizontal(|ui| {
            for &&(id, title, sub) in row {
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
                let highlight = response.hovered() || focus;
                if borders || highlight {
                    let fill = if highlight { c.hover } else { c.surface };
                    let edge = if focus {
                        egui::Stroke::new(1.0_f32, c.accent)
                    } else if borders {
                        egui::Stroke::new(1.0_f32, c.line)
                    } else {
                        egui::Stroke::NONE
                    };
                    p.rect(r, 10, fill, edge, egui::StrokeKind::Inside);
                }
                let center = r.left_center() + vec2(34., 0.);
                let picture = crate::pages::page_pictures::of(id);
                crate::sunset::paint(p, Rect::from_center_size(center, Vec2::splat(35.)), picture);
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
            crate::center::failed(ui, message);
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
                    crate::center::caution(ui, message);
                }
            }
        });
        self.display.show(ui);
        let label = if cfg!(windows) {
            "Open Windows display settings"
        } else {
            "Open desktop display settings"
        };
        if has_page("display") && ui.button(label).clicked() {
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
            settings_card(ui, &format!("Local disk ({})", disk.name), None, |ui| {
                wiz_ui::progress(ui, "Used", progress);
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "{:.1} GiB free of {:.1} GiB",
                        gib(disk.free),
                        gib(disk.total)
                    ));
                    if ui.button("Open in FileWiz").clicked() {
                        self.error = crate::launch_files(&disk.path)
                            .err()
                            .map(|_| "Could not open FileWiz.");
                    }
                });
            });
        }
        if cfg!(windows) && ui.button("Open Windows storage settings").clicked() {
            self.open("storagesense");
        }
    }

    fn open(&mut self, id: &'static str) {
        self.error = (!native_pages::open(id)).then_some("Could not open this system page.");
    }

    fn handoffs(&mut self, ui: &mut Ui) {
        ui.label(if external().is_empty() {
            "No other tools were found."
        } else if cfg!(windows) {
            "These controls still open in Windows Settings."
        } else {
            "These open in a window of their own."
        });
        for (group, links) in external() {
            settings_card(ui, group, None, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for &(name, uri) in links.iter() {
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
struct Specs {
    rows: Vec<(&'static str, String)>,
}
impl Specs {
    fn read() -> Self {
        let mut rows = native_pages::specs();
        rows.push(("ShellWiz version", env!("CARGO_PKG_VERSION").to_owned()));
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
