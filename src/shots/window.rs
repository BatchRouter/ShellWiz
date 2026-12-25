//! What the windows of screenshots share.

use super::native;
use eframe::egui;
use std::time::Duration;

/// The header with its line.
pub const HEADER: f32 = wiz_ui::header::HEIGHT + 1.;

/// Opens one window and runs it until it is closed. `covering` is for one over
/// the whole screen.
pub fn open(
    title: &'static str,
    viewport: egui::ViewportBuilder,
    covering: bool,
    app: impl FnOnce(&eframe::CreationContext<'_>) -> Box<dyn eframe::App>,
) -> Result<(), String> {
    // Every window of ours has the same header, whatever the desktop.
    let viewport = if covering {
        viewport
    } else {
        wiz_ui::frameless(viewport).with_icon(crate::art::icon())
    };
    let options = eframe::NativeOptions {
        viewport,
        centered: false,
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        title,
        options,
        Box::new(move |cc| {
            shellwiz::configure_ui(&cc.egui_ctx, false);
            if let Ok(chosen) = wiz_ui::theme::read() {
                wiz_ui::theme::apply(&cc.egui_ctx, wiz_ui::Product::ShellWiz, chosen);
            }
            cc.egui_ctx
                .options_mut(|options| options.zoom_with_keyboard = false);
            Ok(Box::new(Focused {
                window: shellwiz::native::hwnd(cc),
                covering,
                title,
                frames: 0,
                inner: app(cc),
            }))
        }),
    )
    .map_err(|error| format!("The window did not open. {error}"))
}

/// A window can only get the keyboard once it is on the screen, so it asks
/// for it in its first frames.
struct Focused {
    window: isize,
    covering: bool,
    title: &'static str,
    frames: u8,
    inner: Box<dyn eframe::App>,
}

impl eframe::App for Focused {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.frames < 4 {
            self.frames += 1;
            if self.frames > 1 {
                native::take_keyboard(self.window, self.covering);
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        if self.covering {
            self.inner.ui(ui, frame);
            return;
        }
        let mut room = ui.max_rect();
        let header = wiz_ui::Header::new(wiz_ui::Product::ShellWiz).title(self.title);
        header.window().show_inside(ui, |_| {});
        room.min.y += HEADER;
        self.inner
            .ui(&mut crate::region(ui, room, "content"), frame);
    }
}

pub fn close(ctx: &egui::Context) {
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
}

/// A key that was pressed, which nothing else then sees.
pub fn pressed(ctx: &egui::Context, modifiers: egui::Modifiers, key: egui::Key) -> bool {
    ctx.input_mut(|input| input.consume_key(modifiers, key))
}

/// Whether something with the keyboard gets Enter and the arrows itself.
pub fn busy(ctx: &egui::Context) -> bool {
    ctx.memory(|memory| memory.focused().is_some())
}

/// One sentence in a small window, for something that did not work.
pub fn notice(sentence: &str) {
    struct Notice(String);
    impl eframe::App for Notice {
        fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
            let ctx = ui.ctx().clone();
            let colors = wiz_ui::palette(&ctx);
            let all = ui.max_rect();
            ui.painter().rect_filled(all, 0., colors.bg);
            ui.vertical_centered(|ui| {
                ui.add_space(24.);
                ui.label(&self.0);
                ui.add_space(12.);
                let ok = wiz_ui::Button::primary(wiz_ui::Icon::Check, "Close");
                if ui.add(ok).clicked() || pressed(&ctx, Default::default(), egui::Key::Escape) {
                    close(&ctx);
                }
            });
        }
    }
    let viewport = egui::ViewportBuilder::default()
        .with_title("Screenshot")
        .with_inner_size([420., 130. + HEADER])
        .with_resizable(false);
    let text = sentence.to_owned();
    if let Err(error) = open("Screenshot", viewport, false, |_| Box::new(Notice(text))) {
        crate::log(&error);
    }
}
