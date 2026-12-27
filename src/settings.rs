//! The settings window is a native top-level viewport. Its lifetime and focus are
//! independent of the clipped, transient taskbar panels.
use crate::{
    Action, App, Mode, Model, Panel, art, desktop, mixer::Mixer, native, network::Network,
};
use eframe::egui::{
    self, Align, Align2, Context, Rect, Ui, ViewportCommand, ViewportId, pos2, vec2,
};
use std::time::Instant;
use wiz_ui::{Button, Icon, Product, fonts, icons};

pub const TITLE: &str = "Settings";
/// The name of the settings window among the running apps.
pub const APP: &str = "Settings";

#[derive(Default)]
pub struct Center {
    pub open: bool,
    focus: bool,
    /// Since when a new window waits for the keyboard.
    waits: Option<Instant>,
    viewport: Option<egui::ViewportBuilder>,
    views: Views,
    flyout: Views,
}

#[derive(Default)]
pub struct Views {
    mixer: Option<Mixer>,
    network: Option<Network>,
    #[cfg(not(target_os = "linux"))]
    pub system: crate::system_controls::SystemControls,
    pub machine: crate::machine::Machine,
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub pages: crate::pages::States,
    /// What the search in the window pointed at last.
    pub pointed: Option<crate::mark::Place>,
}

impl Views {
    pub fn retain(&mut self, page: &str) {
        if page != "network" {
            self.network = None;
        }
        if page != "sound" {
            self.mixer = None;
        }
    }
    pub fn show(&mut self, ui: &mut Ui, page: &str) {
        self.retain(page);
        if page == "network" {
            self.network.get_or_insert_default().show(ui);
        } else {
            self.mixer.get_or_insert_default().show(ui);
        }
    }
    /// The company network the list was asked to sign in to.
    #[cfg(target_os = "linux")]
    pub fn wanted_company(&mut self) -> Option<Vec<u8>> {
        self.network.as_mut()?.wanted_company()
    }
    #[cfg(target_os = "linux")]
    pub fn radios_changed(&mut self) {
        if let Some(network) = &mut self.network {
            network.radios_changed();
        }
    }
}

impl App {
    pub(crate) fn open_settings(&mut self, ctx: &Context, page: Option<&'static str>) {
        if self.capture {
            self.panel(Panel::Settings);
            return;
        }
        #[cfg(target_os = "linux")]
        let code = page.map_or(Some(2), crate::pages::code).unwrap_or(2);
        #[cfg(not(target_os = "linux"))]
        let code = match page {
            Some("network") => 9,
            Some("sound") => 10,
            _ => 2,
        };
        if let Mode::Backdrop(parent, _) = self.mode {
            native::notify(parent, code);
            return;
        }
        // Settings needs the keyboard next. A program that has given it back
        // cannot bring its own window to the front on Windows.
        self.return_focus = None;
        self.panel(Panel::Closed);
        if self.bars.as_ref().is_some_and(|bars| bars.forward(code)) {
            return;
        }
        if let Some(page) = page {
            crate::pages::opened(page);
            self.model.settings = wiz_ui::settings::SettingsState::on_page(page);
        } else if !self.settings.open {
            self.model.settings = wiz_ui::settings::SettingsState::on_page("home");
        }
        self.settings.focus = self.settings.open;
        self.settings.open = true;
        ctx.request_repaint();
    }
}

impl Center {
    /// The Apps page shows this app and its question when it opens.
    #[cfg(target_os = "linux")]
    pub fn ask_to_remove(&mut self, app: std::path::PathBuf) {
        self.views.pages.get::<crate::pages::apps::Apps>().ask(app);
    }

    /// Brings the window to the front with the next picture.
    #[cfg(windows)]
    pub fn raise(&mut self) {
        self.focus = true;
    }

    pub fn dismiss_flyout(&mut self) {
        self.flyout.retain("");
    }

    pub fn window(&mut self, ctx: &Context, model: &mut Model) -> Option<Action> {
        let id = ViewportId::from_hash_of("shellwiz-settings");
        if std::mem::take(&mut self.focus) {
            ctx.send_viewport_cmd_to(id, ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
        }
        if self.viewport.is_none() {
            self.waits = Some(Instant::now());
        }
        let builder = self
            .viewport
            .get_or_insert_with(|| {
                let work = native::work();
                let scale = ctx.pixels_per_point();
                let area = vec2(
                    (work.right - work.left) as f32,
                    (work.bottom - work.top) as f32,
                ) / scale;
                let size = vec2(
                    (area.x - 64.).clamp(660., 1000.),
                    (area.y - 96.).clamp(450., 724.),
                );
                let offset = (area - size) * 0.5;
                let window = wiz_ui::frameless(egui::ViewportBuilder::default())
                    .with_title(TITLE)
                    .with_taskbar(true)
                    .with_resizable(true)
                    .with_min_inner_size([632., 438.])
                    .with_inner_size(size)
                    .with_position(pos2(
                        work.left as f32 / scale + offset.x,
                        work.top as f32 / scale + offset.y - 12.,
                    ))
                    .with_icon(art::icon())
                    .with_active(true);
                wiz_ui::start::fit(window)
            })
            .clone();
        let mut closed = false;
        let outcome = ctx.show_viewport_immediate(id, builder, |ui, _| {
            closed = ui.input(|i| i.viewport().close_requested());
            if closed {
                return None;
            }
            crate::access::window(ui.ctx(), TITLE);
            let focused = ui.input(|i| i.viewport().focused) == Some(true);
            self.waits.take_if(|_| focused);
            self.waits
                .take_if(|since| !crate::access::ask_for_keys(ui.ctx(), *since));
            let bounds = ui.max_rect();
            let mut page = crate::region(ui, bounds, "settings_window");
            let action = desktop::settings(&mut page, model, &mut self.views);
            #[cfg(debug_assertions)]
            crate::text_check::look(page.ctx(), TITLE);
            action
        });
        if closed
            || matches!(
                outcome,
                Some(Action::Dismiss | Action::Session | Action::Exit)
            )
        {
            self.open = false;
            self.viewport = None;
            model.signin = None;
            self.views = Views::default();
            ctx.request_repaint();
        }
        outcome.filter(|action| !matches!(action, Action::Dismiss))
    }

    pub fn flyout(&mut self, ui: &mut Ui, panel: Panel, capture: bool) -> Option<Action> {
        let (page, title, glyph, link) = match panel {
            Panel::Network => ("network", "Network", Icon::Network, "Network settings"),
            _ => ("sound", "Audio mixer", Icon::Audio, "Sound settings"),
        };
        let r = ui.max_rect();
        let c = wiz_ui::theme::current(Product::ShellWiz);
        let footer = r.bottom() - 54.;
        crate::tray::draw_surface(ui.painter(), r);
        let center = pos2(r.left() + 28., r.top() + 29.);
        icons::paint(
            ui.painter(),
            Rect::from_center_size(center, vec2(21., 21.)),
            glyph,
            c.accent,
            c.accent,
        );
        ui.painter().text(
            center + vec2(21., 0.),
            Align2::LEFT_CENTER,
            title,
            fonts::font(ui.ctx(), 18., fonts::HEADING),
            c.text,
        );
        let close = Rect::from_center_size(pos2(r.right() - 30., center.y), vec2(32., 32.));
        let x = crate::tray::button(ui, close, "close_controls", "Close");
        icons::paint(
            ui.painter(),
            close.shrink(8.),
            Icon::Close,
            c.muted,
            c.muted,
        );
        if x.clicked() {
            return Some(Action::Dismiss);
        }
        let body = Rect::from_min_max(r.min + vec2(15., 56.), pos2(r.right() - 15., footer - 10.));
        let mut content = crate::region(ui, body, page);
        if capture {
            if panel == Panel::Network {
                crate::network::sample(&mut content);
            } else {
                crate::mixer::sample(&mut content);
            }
        } else {
            self.flyout.show(&mut content, page);
        }
        let left = Rect::from_min_size(pos2(r.left() + 14., footer + 10.), vec2(142., 34.));
        let right = Rect::from_min_size(pos2(r.right() - 185., footer + 10.), vec2(171., 34.));
        if desktop::place(
            ui,
            left,
            Align::Min,
            Button::quiet(Icon::Back, "Quick settings"),
        ) {
            return Some(Action::Quick);
        }
        if desktop::place(ui, right, Align::Max, Button::quiet(Icon::Settings, link)) {
            return Some(Action::SettingsPage(page));
        }
        None
    }
}
