//! The windows of a recording: the count before it, and what can be done with
//! it afterwards. Each is a process of its own.

use super::window::{self, close, pressed};
use crate::record::{self, Choice};
use eframe::egui::{self, Key, Modifiers, RichText};
use shellwiz::catalog::{self, Entry, Kind};
use std::{
    cell::Cell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    thread,
    time::{Duration, Instant},
};
use wiz_ui::{Button, Icon, fonts};

const COUNT: u64 = 3;
const TITLE: &str = "Record the screen";

fn viewport(width: f32, height: f32) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([width, height + window::HEADER])
        .with_resizable(false)
        .with_always_on_top()
}

/// The whole of it: check, count and ask the taskbar to record.
pub fn count(file: &Path) -> Result<(), String> {
    let text = fs::read(file);
    let _ = fs::remove_file(file);
    let choice: Choice = text
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .ok_or("Recording could not start.")?;
    let Some(_only) = record::counting() else {
        return Ok(());
    };
    if let Some(sentence) = record::unable(&choice) {
        return Err(sentence);
    }
    if !counted()? {
        return Ok(());
    }
    // The window takes a moment to leave the screen.
    thread::sleep(Duration::from_millis(400));
    record::ask_start(&choice)
}

/// Whether to go on. It can be skipped and cancelled.
fn counted() -> Result<bool, String> {
    struct Count {
        began: Instant,
        go: Rc<Cell<bool>>,
    }
    impl eframe::App for Count {
        fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
            let ctx = ui.ctx().clone();
            let colors = wiz_ui::palette(&ctx);
            ui.painter().rect_filled(ui.max_rect(), 0., colors.bg);
            let passed = self.began.elapsed();
            let left = COUNT.saturating_sub(passed.as_secs());
            let cancel = pressed(&ctx, Modifiers::NONE, Key::Escape);
            let mut now = pressed(&ctx, Modifiers::NONE, Key::Enter);
            let mut stop = cancel;
            ui.vertical_centered(|ui| {
                ui.add_space(12.);
                let number = fonts::weight(&ctx, left.max(1).to_string(), fonts::HEADING);
                ui.label(number.size(40.).color(colors.text));
                ui.label(RichText::new("Recording starts soon.").color(colors.muted));
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    ui.add_space((ui.available_width() - 250.).max(0.) / 2.);
                    now |= ui.add(Button::primary(Icon::Play, "Start now")).clicked();
                    stop |= ui.add(Button::quiet(Icon::Close, "Cancel")).clicked();
                });
            });
            if stop {
                close(&ctx);
            } else if now || left == 0 {
                self.go.set(true);
                close(&ctx);
            } else {
                let next = 1000 - u64::from(passed.subsec_millis());
                ctx.request_repaint_after(Duration::from_millis(next));
            }
        }
    }
    let go = Rc::new(Cell::new(false));
    let said = Rc::clone(&go);
    window::open(TITLE, viewport(340., 170.), false, move |_| {
        Box::new(Count {
            began: Instant::now(),
            go: said,
        })
    })?;
    Ok(go.get())
}

/// Hands the choice to the process that counts.
pub fn begin(choice: &Choice) -> Result<(), String> {
    let text = serde_json::to_vec(choice).map_err(|error| error.to_string())?;
    let file = super::save::runtime_file(&text)?;
    super::spawn(&["record-count", &file.to_string_lossy()])
}

/// Says what became of a recording.
pub fn recorded(file: Option<&Path>, sentence: &str) -> Result<(), String> {
    let file = file.map(|file| file.to_string_lossy().into_owned());
    super::spawn(&["record-done", sentence, file.as_deref().unwrap_or("")])
}

fn entry(path: &Path, kind: Kind) -> Entry {
    Entry {
        label: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        path: path.to_owned(),
        kind,
    }
}

/// Into the Trash, so that a wrong press can be undone.
fn delete(file: &Path) -> Result<(), String> {
    let name = file.to_string_lossy();
    crate::control::run("gio", &["trash", &name], Duration::from_secs(20))
        .map(drop)
        .map_err(|_| "The recording could not be moved to the Trash.".into())
}

/// The message afterwards, with what can be done with the file.
pub fn done(sentence: &str, file: Option<PathBuf>) -> Result<(), String> {
    struct Done {
        sentence: String,
        file: Option<PathBuf>,
        failed: Option<String>,
    }
    impl Done {
        /// Closes when it worked, and says why when not.
        fn after(&mut self, ctx: &egui::Context, done: Result<(), String>) {
            match done {
                Ok(()) => close(ctx),
                Err(error) => self.failed = Some(error),
            }
        }
    }
    impl eframe::App for Done {
        fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
            let ctx = ui.ctx().clone();
            let colors = wiz_ui::palette(&ctx);
            ui.painter().rect_filled(ui.max_rect(), 0., colors.bg);
            if pressed(&ctx, Modifiers::NONE, Key::Escape) {
                close(&ctx);
            }
            egui::Frame::NONE.inner_margin(16).show(ui, |ui| {
                ui.label(&self.sentence);
                let file = self.file.clone();
                if let Some(file) = &file {
                    let name = entry(file, Kind::File).label;
                    ui.label(RichText::new(name).color(colors.muted));
                }
                if let Some(failed) = &self.failed {
                    ui.label(RichText::new(failed).color(colors.warning));
                }
                ui.add_space(12.);
                ui.horizontal(|ui| {
                    let Some(file) = file else {
                        if ui.add(Button::primary(Icon::Check, "Close")).clicked() {
                            close(&ctx);
                        }
                        return;
                    };
                    if ui.add(Button::primary(Icon::Play, "Open")).clicked() {
                        self.after(&ctx, catalog::launch(&entry(&file, Kind::File)));
                    }
                    let folder = Button::quiet(Icon::Folder, "Show in folder");
                    if ui.add(folder).clicked()
                        && let Some(folder) = file.parent()
                    {
                        self.after(&ctx, catalog::launch(&entry(folder, Kind::Folder)));
                    }
                    if ui.add(Button::quiet(Icon::Trash, "Delete")).clicked() {
                        self.after(&ctx, delete(&file));
                    }
                });
            });
        }
    }
    let app = Done {
        sentence: sentence.to_owned(),
        file,
        failed: None,
    };
    window::open(TITLE, viewport(470., 130.), false, |_| Box::new(app))
}
