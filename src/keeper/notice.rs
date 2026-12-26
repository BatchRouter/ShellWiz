//! The one message of safe mode, in a window of its own so that it does not
//! share the fate of the taskbar.
use eframe::egui::{self, Ui};
use std::{
    process::Command,
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
};
use wiz_ui::{Button, Icon};

pub const OPTION: &str = "--safe-notice";
const AGAIN: i32 = 10;
const SETTINGS: i32 = 11;
const TITLE: &str = "Safe mode";
const WIDTH: f32 = 520.;
const TEXT: &str = "Something here stopped three times in a minute, so it started with less.";
const OFF: &str = "Turned off for now: your colors, the tray icons of apps, and the desktop with \
                   its icons, widgets and picture. Your saved settings are not changed.";

/// The process of the message, or 0.
static WINDOW: AtomicU32 = AtomicU32::new(0);

/// The process of a message that is on the screen. Its buttons do nothing once
/// the one that showed it is gone, so it has to be closed with it.
pub fn open() -> Option<u32> {
    Some(WINDOW.load(Ordering::Acquire)).filter(|window| *window != 0)
}

/// Shows the message, once at a time, and calls `again` when asked to.
pub fn tell(again: impl FnOnce() + Send + 'static) {
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        let status = std::env::current_exe()
            .and_then(|program| Command::new(program).arg(OPTION).spawn())
            .and_then(|mut window| {
                WINDOW.store(window.id(), Ordering::Release);
                window.wait()
            });
        WINDOW.store(0, Ordering::Release);
        OPEN.store(false, Ordering::Release);
        match status.map(|status| status.code()) {
            Ok(Some(AGAIN)) => again(),
            Ok(Some(SETTINGS)) => settings(),
            Ok(_) => {}
            Err(error) => crate::log(&format!("Safe mode could not say so: {error}")),
        }
    });
}

fn settings() {
    #[cfg(target_os = "linux")]
    if let Err(error) = crate::current::remote(&["--settings".into()]) {
        crate::log(&error);
    }
}

struct Notice(std::sync::Arc<std::sync::atomic::AtomicI32>);

impl eframe::App for Notice {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        // Every window of ours has the same header, whatever the desktop.
        let header = wiz_ui::Header::new(wiz_ui::Product::ShellWiz).title(TITLE);
        header.window().show_inside(ui, |_| {});
        let fill = wiz_ui::palette(ui.ctx()).bg;
        let frame = egui::Frame::new().fill(fill).inner_margin(16);
        let body = egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(fill))
            .show_inside(ui, |ui| frame.show(ui, |ui| self.body(ui)).response);
        // As high as what is in it, which depends on the fonts and the scale.
        let height = body.inner.rect.bottom();
        if (height - ui.ctx().content_rect().height()).abs() > 1. {
            let size = egui::vec2(WIDTH, height.ceil());
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }
    }
}

impl Notice {
    fn body(&self, ui: &mut Ui) {
        ui.label(TEXT);
        ui.add_space(6.);
        ui.label(OFF);
        ui.add_space(14.);
        ui.horizontal(|ui| {
            let mut chosen = None;
            let again = Button::primary(Icon::Refresh, "Try again with everything");
            if ui.add(again).clicked() {
                chosen = Some(AGAIN);
            }
            let settings = Button::secondary(Icon::Settings, "Open settings");
            if cfg!(target_os = "linux") && ui.add(settings).clicked() {
                chosen = Some(SETTINGS);
            }
            if let Some(code) = chosen {
                self.0.store(code, Ordering::Release);
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }
}

/// The window itself. Its exit code says what was chosen.
pub fn show() -> Result<(), String> {
    let chosen = std::sync::Arc::new(std::sync::atomic::AtomicI32::new(0));
    let told = chosen.clone();
    let options = eframe::NativeOptions {
        viewport: wiz_ui::frameless(egui::ViewportBuilder::default())
            // The first frame corrects the height.
            .with_inner_size([WIDTH, 200.])
            .with_resizable(false)
            .with_icon(crate::art::icon()),
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            shellwiz::configure_ui(&cc.egui_ctx, true);
            Ok(Box::new(Notice(told)))
        }),
    )
    .map_err(|error| format!("Could not start the renderer. {error}"))?;
    match chosen.load(Ordering::Acquire) {
        0 => Ok(()),
        code => std::process::exit(code),
    }
}
