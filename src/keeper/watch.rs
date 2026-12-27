//! Remembers the open settings page, so that it comes back after a crash.
use crate::App;
use eframe::egui::{self, Ui};

fn page_file() -> Option<std::path::PathBuf> {
    super::file("page")
}

pub(super) fn saved() -> Option<String> {
    let page = std::fs::read_to_string(page_file()?).ok()?;
    crate::pages::known(page.trim()).map(str::to_owned)
}

fn forget() {
    if let Some(path) = page_file() {
        let _ = std::fs::remove_file(path);
    }
}

pub struct Watch {
    app: App,
    noted: Option<&'static str>,
}

impl Watch {
    pub fn new(app: App) -> Self {
        // Only the taskbar of the session gets here, so what an earlier one
        // left is stale. A second start must not touch it.
        if super::kept() {
            forget();
        }
        Self { app, noted: None }
    }

    fn open_page(&self) -> Option<&'static str> {
        let groups = self.app.settings.open.then(crate::pages::groups)?;
        let pages: Vec<_> = groups
            .iter()
            .flat_map(|(_, pages)| *pages)
            .copied()
            .collect();
        let page = self.app.model.settings.selected(&pages)?;
        crate::pages::known(page.id)
    }

    fn note(&mut self) {
        let page = self.open_page();
        if !super::kept() || page == self.noted {
            return;
        }
        self.noted = page;
        // Writing a file must not hold up a frame.
        std::thread::spawn(move || match (page, page_file()) {
            (Some(page), Some(path)) => {
                if let Err(error) = std::fs::write(path, page) {
                    crate::log(&format!("Remembering the open page: {error}"));
                }
            }
            _ => forget(),
        });
    }
}

impl eframe::App for Watch {
    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        self.app.clear_color(visuals)
    }

    fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        self.app.raw_input_hook(ctx, input);
    }

    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.app.logic(ctx, frame);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        self.note();
        #[cfg(windows)]
        if super::kept() {
            crate::renew::drawn();
        }
    }
}
