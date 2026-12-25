//! What the windows of screenshots share.

use eframe::egui;

/// Opens one window and runs it until it is closed.
pub fn open(
    title: &'static str,
    viewport: egui::ViewportBuilder,
    app: impl FnOnce(&eframe::CreationContext<'_>) -> Box<dyn eframe::App>,
) -> Result<(), String> {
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
            Ok(app(cc))
        }),
    )
    .map_err(|error| format!("The window did not open. {error}"))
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
        .with_inner_size([420., 130.])
        .with_resizable(false);
    let text = sentence.to_owned();
    if let Err(error) = open("Screenshot", viewport, |_| Box::new(Notice(text))) {
        crate::log(&error);
    }
}
