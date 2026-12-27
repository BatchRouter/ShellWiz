//! Scanners: find one, look first, and save a picture or a PDF.
#[path = "scanners/area.rs"]
mod area;
#[path = "../linux/pages/scanners.rs"]
mod native;
#[path = "scanners/pdf.rs"]
mod pdf;
#[path = "scanners/preview.rs"]
mod preview;
#[path = "scanners/work.rs"]
mod work;

use crate::center::{self, Job};
use eframe::egui::{self, Rect, TextureHandle, TextureOptions, Ui};
use native::read::{Choice, Device, Options, closest};
use native::{Order, Stop, Watch};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use wiz_ui::{Button, Empty, Icon, settings::settings_card};
use work::Done;

pub const PAGE: super::Page = super::Page {
    id: "scanners",
    title: "Scanners",
    words: "scan scanner picture photo document pdf paper copy",
    rows: &[],
    show: |ui, shown| shown.state::<Scanners>().show(ui),
};

static FOUND: AtomicBool = AtomicBool::new(false);

/// Whether the list at the side has the page. Looking for scanners is slow, so
/// it appears once one was found, or after the page was asked for.
pub fn listed() -> bool {
    FOUND.load(Ordering::Relaxed)
}

/// The lowest resolution that still shows what is on the glass.
const LOOK: u32 = 75;

#[derive(Default)]
pub struct Scanners {
    search: Job<Result<Vec<Device>, String>>,
    devices: Option<Result<Vec<Device>, String>>,
    chosen: usize,
    ask: Job<Result<Options, String>>,
    options: Option<Result<Options, String>>,
    /// The part to scan, as shares of the whole area.
    area: Option<Rect>,
    as_pdf: bool,
    pages: Vec<pdf::Sheet>,
    folder: Option<PathBuf>,
    /// Reading where scans go, and choosing another folder.
    remembered: Job<Option<PathBuf>>,
    picker: Job<Result<Option<PathBuf>, String>>,
    opening: Job<Result<(), String>>,
    running: Job<Done>,
    watch: Option<Arc<Watch>>,
    preview: Option<TextureHandle>,
    held: Option<area::Drag>,
    saved: Option<(PathBuf, usize)>,
    error: Option<String>,
}

/// Leaving the window ends the scan as well.
impl Drop for Scanners {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[derive(Clone, Copy)]
enum Act {
    Look,
    Scan,
    Add,
    Finish,
}

fn feeder(options: &Options) -> bool {
    options
        .sources
        .iter()
        .any(|c| c.value == options.source && c.label.starts_with("Paper feeder"))
}

/// A list of values to pick one from. True when another one was picked.
fn pick(ui: &mut Ui, name: &str, choices: &[Choice], value: &mut String) -> bool {
    let mut changed = false;
    center::row(ui, name, "", |ui| {
        let now = choices.iter().find(|choice| choice.value == *value);
        let now = now.map_or(value.as_str(), |choice| choice.label.as_str());
        egui::ComboBox::from_id_salt(name)
            .width(220.)
            .selected_text(now.to_owned())
            .show_ui(ui, |ui| {
                for choice in choices {
                    let current = choice.value == *value;
                    if ui.selectable_label(current, &choice.label).clicked() && !current {
                        value.clone_from(&choice.value);
                        changed = true;
                    }
                }
            });
    });
    changed
}

fn plain(value: &str) -> Choice {
    Choice {
        value: value.to_owned(),
        label: value.to_owned(),
    }
}

impl Scanners {
    fn cancel(&self) {
        if let Some(watch) = &self.watch {
            watch.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn look_again(&mut self, ui: &Ui) {
        self.devices = None;
        self.options = None;
        self.preview = None;
        self.search.start(ui, native::find);
    }

    fn device(&self) -> Option<&Device> {
        self.devices.as_ref()?.as_ref().ok()?.get(self.chosen)
    }

    fn read_options(&mut self, ui: &Ui, source: Option<String>) {
        if let Some(name) = self.device().map(|device| device.name.clone()) {
            self.ask
                .start(ui, move || native::options(&name, source.as_deref()));
        }
    }

    fn update(&mut self, ui: &Ui) {
        if let Some(found) = self.search.finished() {
            if found.as_ref().is_ok_and(|found| !found.is_empty()) {
                FOUND.store(true, Ordering::Relaxed);
            }
            self.devices = Some(found);
            self.chosen = 0;
            self.read_options(ui, None);
        }
        if let Some(mut new) = self.ask.finished() {
            // What was chosen stays, where the new place for paper has it too.
            if let (Ok(new), Some(Ok(old))) = (&mut new, &self.options) {
                if new.modes.iter().any(|choice| choice.value == old.mode) {
                    new.mode.clone_from(&old.mode);
                }
                if let Some(near) = closest(&new.resolutions, old.resolution) {
                    new.resolution = near;
                }
            }
            self.options = Some(new);
        }
        if let Some(picked) = self.picker.finished() {
            match picked {
                Ok(Some(folder)) => self.folder = Some(folder),
                Ok(None) => {}
                Err(error) => self.error = Some(error),
            }
        }
        if let Some(done) = self.running.finished() {
            self.watch = None;
            self.finished(ui, done);
        }
        if self.devices.is_none() && !self.search.busy() {
            self.search.start(ui, native::find);
        }
        if let Some(Some(folder)) = self.remembered.finished() {
            self.folder = Some(folder);
        }
        if let Some(Err(error)) = self.opening.finished() {
            self.error = Some(error);
        }
        if self.folder.is_none() && !self.remembered.busy() {
            self.remembered.start(ui, native::folder);
        }
    }

    fn finished(&mut self, ui: &Ui, done: Done) {
        let stop = match done {
            Done::Looked(Ok(picture)) => {
                let load = ui
                    .ctx()
                    .load_texture("scan", picture, TextureOptions::LINEAR);
                self.preview = Some(load);
                return;
            }
            Done::Saved(Ok(saved)) => {
                self.pages.clear();
                self.saved = Some(saved);
                return;
            }
            Done::Added(Ok(pages)) => return self.pages.extend(pages),
            Done::Looked(Err(stop)) | Done::Saved(Err(stop)) | Done::Added(Err(stop)) => stop,
        };
        if let Stop::Failed(why) = stop {
            self.error = Some(why);
        }
    }

    fn order(&self, look: bool) -> Option<Order> {
        let options = self.options.as_ref()?.as_ref().ok()?;
        let area = if look {
            area::whole()
        } else {
            self.area.unwrap_or_else(area::whole)
        };
        let resolution = if look {
            let enough = options.resolutions.iter().filter(|&&step| step >= LOOK);
            enough.min().or(options.resolutions.iter().max()).copied()
        } else {
            (options.resolution > 0).then_some(options.resolution)
        };
        Some(Order {
            device: self.device()?.name.clone(),
            source: (!options.sources.is_empty()).then(|| options.source.clone()),
            mode: (!options.modes.is_empty()).then(|| options.mode.clone()),
            resolution,
            area: options
                .area
                .map(|(width, height)| area::millimetres(area, width, height)),
            all_sheets: !look && feeder(options),
        })
    }

    fn act(&mut self, ui: &Ui, act: Act) {
        self.error = None;
        self.saved = None;
        let Some(folder) = self.folder.clone() else {
            self.error = Some("Choose a folder first.".into());
            return;
        };
        if let Act::Finish = act {
            let pages = self.pages.clone();
            return self
                .running
                .start(ui, move || work::finish(&pages, &folder));
        }
        let Some(order) = self.order(matches!(act, Act::Look)) else {
            return;
        };
        let watch = Arc::new(Watch::default());
        self.watch = Some(watch.clone());
        let as_pdf = self.as_pdf;
        self.running.start(ui, move || match act {
            Act::Look => work::look(&order, &watch),
            Act::Add => work::add(&order, &watch),
            _ => work::scan(&order, &watch, &folder, as_pdf),
        });
    }

    fn show(&mut self, ui: &mut Ui) {
        self.update(ui);
        let devices = match &self.devices {
            None => return center::waiting(ui, "Looking for scanners. This can take a minute."),
            Some(Err(error)) => {
                center::caution(ui, error);
                return self.again(ui);
            }
            Some(Ok(devices)) => devices,
        };
        if devices.is_empty() {
            let empty = Empty::new(
                Icon::Scan,
                "No scanner was found",
                "Turn it on and look again.",
            );
            if empty
                .button("Look again")
                .show(ui)
                .is_some_and(|button| button.clicked())
            {
                self.look_again(ui);
            }
            return;
        }
        let devices: Vec<_> = devices
            .iter()
            .map(|device| Choice {
                value: device.name.clone(),
                label: device.title.clone(),
            })
            .collect();
        let idle = !self.running.busy();
        let mut other = false;
        let mut again = false;
        settings_card(ui, "Scanner", None, |ui| {
            ui.add_enabled_ui(idle, |ui| {
                let mut name = devices
                    .get(self.chosen)
                    .map(|choice| choice.value.clone())
                    .unwrap_or_default();
                if pick(ui, "Scanner", &devices, &mut name) {
                    self.chosen = devices.iter().position(|c| c.value == name).unwrap_or(0);
                    other = true;
                }
                again = ui
                    .add(Button::secondary(Icon::Refresh, "Look again"))
                    .clicked();
            });
        });
        if again {
            return self.look_again(ui);
        }
        if other {
            self.options = None;
            self.area = None;
            self.preview = None;
            self.read_options(ui, None);
        }
        let options = match self.options.take() {
            None => return center::waiting(ui, "Asking the scanner what it can do"),
            Some(Err(error)) => {
                center::caution(ui, &error);
                self.options = Some(Err(error));
                return;
            }
            Some(Ok(options)) => options,
        };
        let mut options = options;
        let mut source = false;
        let mut act = None;
        settings_card(ui, "Scan", None, |ui| {
            ui.add_enabled_ui(idle && !self.ask.busy(), |ui| {
                source = self.choices(ui, &mut options);
            });
            self.destination(ui, idle);
            self.buttons(ui, &options, &mut act);
        });
        if source {
            self.area = None;
            self.preview = None;
            self.read_options(ui, Some(options.source.clone()));
        }
        self.options = Some(Ok(options));
        if let Some(picture) = self.preview.clone() {
            let mut area = self.area.unwrap_or_else(area::whole);
            settings_card(
                ui,
                "Preview",
                Some("Drag to choose what is scanned."),
                |ui| {
                    ui.add_enabled_ui(idle, |ui| {
                        preview::show(ui, &picture, &mut area, &mut self.held);
                    });
                },
            );
            self.area = Some(area);
        }
        if let Some(act) = act {
            self.act(ui, act);
        }
    }

    fn again(&mut self, ui: &mut Ui) {
        if ui
            .add(Button::secondary(Icon::Refresh, "Look again"))
            .clicked()
        {
            self.look_again(ui);
        }
    }

    /// The rows for what the device offers. True when the paper moved.
    fn choices(&mut self, ui: &mut Ui, options: &mut Options) -> bool {
        let mut source = false;
        if options.sources.len() > 1 {
            source = pick(ui, "Paper", &options.sources, &mut options.source);
        }
        if options.modes.len() > 1 {
            pick(ui, "Colors", &options.modes, &mut options.mode);
        }
        if options.resolutions.len() > 1 {
            let choices: Vec<_> = options
                .resolutions
                .iter()
                .map(|step| Choice {
                    value: step.to_string(),
                    label: format!("{step} dots per inch"),
                })
                .collect();
            let mut now = options.resolution.to_string();
            if pick(ui, "Sharpness", &choices, &mut now) {
                options.resolution = now.parse().unwrap_or(options.resolution);
            }
        }
        if let Some((width, height)) = options.area {
            let sizes = area::sizes(width, height);
            let area = self.area.unwrap_or_else(area::whole);
            let choices: Vec<_> = sizes.iter().map(|(name, _)| plain(name)).collect();
            let mut now = area::name(&sizes, area).to_owned();
            if pick(ui, "Page size", &choices, &mut now) {
                self.area = sizes.iter().find(|s| s.0 == now).map(|s| s.1);
            }
        }
        let kinds = [plain("Picture"), plain("PDF")];
        let mut kind = kinds[usize::from(self.as_pdf)].value.clone();
        ui.add_enabled_ui(self.pages.is_empty(), |ui| {
            if pick(ui, "Save as", &kinds, &mut kind) {
                self.as_pdf = kind == "PDF";
            }
        });
        source
    }

    fn destination(&mut self, ui: &mut Ui, idle: bool) {
        let folder = self
            .folder
            .as_ref()
            .map(|folder| folder.display().to_string());
        let folder = folder.unwrap_or_default();
        let pressed = center::row(ui, "Folder", &folder, |ui| {
            let button = Button::secondary(Icon::Folder, "Choose");
            ui.add_enabled(idle && !self.picker.busy(), button)
                .clicked()
        });
        if pressed {
            self.picker.start(ui, || {
                let picked = native::pick_folder()?;
                if let Some(folder) = &picked {
                    native::keep_folder(folder)?;
                }
                Ok(picked)
            });
        }
    }

    fn buttons(&mut self, ui: &mut Ui, options: &Options, act: &mut Option<Act>) {
        if let Some(watch) = &self.watch {
            let sheet = watch.sheet();
            let text = if feeder(options) {
                format!("Scanning sheet {sheet}")
            } else {
                "Scanning".to_owned()
            };
            center::muted(ui, &text);
            wiz_ui::progress(ui, &text, watch.share());
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            if ui.add(Button::secondary(Icon::Close, "Cancel")).clicked() {
                self.cancel();
            }
            return;
        }
        if self.running.busy() {
            return center::waiting(ui, "Saving");
        }
        if let Some(error) = &self.error {
            center::failed(ui, error);
        }
        let ready = !self.ask.busy();
        let count = self.pages.len();
        if count > 0 {
            let pages = if count == 1 { "page" } else { "pages" };
            center::muted(ui, &format!("{count} {pages} ready for the PDF."));
        }
        ui.add_enabled_ui(ready, |ui| {
            ui.horizontal(|ui| {
                if count > 0 {
                    if ui.add(Button::primary(Icon::Check, "Finish")).clicked() {
                        *act = Some(Act::Finish);
                    }
                } else if ui.add(Button::primary(Icon::Scan, "Scan")).clicked() {
                    *act = Some(Act::Scan);
                }
                if self.as_pdf
                    && ui
                        .add(Button::secondary(Icon::Plus, "Add a page"))
                        .clicked()
                {
                    *act = Some(Act::Add);
                }
                if count > 0 {
                    if ui.add(Button::secondary(Icon::Trash, "Discard")).clicked() {
                        self.pages.clear();
                    }
                } else if !feeder(options)
                    && ui
                        .add(Button::secondary(Icon::View, "Look first"))
                        .clicked()
                {
                    *act = Some(Act::Look);
                }
            });
        });
        self.result(ui);
    }

    fn result(&mut self, ui: &mut Ui) {
        let Some((path, count)) = &self.saved else {
            return;
        };
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let detail = match count {
            1 => "Saved.".to_owned(),
            _ if path.extension().is_some_and(|end| end == "pdf") => {
                format!("Saved, {count} pages.")
            }
            _ => format!("Saved, the first of {count} pictures."),
        };
        let (mut open, mut folder) = (false, false);
        center::row(ui, &name, &detail, |ui| {
            folder = ui
                .add(Button::secondary(Icon::Folder, "Show in folder"))
                .clicked();
            open = ui.add(Button::secondary(Icon::Open, "Open")).clicked();
        });
        let target = if open {
            Some(path.clone())
        } else if folder {
            path.parent().map(PathBuf::from)
        } else {
            None
        };
        if let Some(target) = target {
            self.opening.start(ui, move || native::show(&target));
        }
    }
}
