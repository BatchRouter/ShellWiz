//! Which panel is open, where it is and when it closes.
use super::*;
use crate::bar_edge::Dock;

#[path = "panel_motion.rs"]
pub(super) mod panel_motion;

/// What the panel is called when it opens.
pub(super) fn panel_name(panel: Panel) -> Option<&'static str> {
    Some(match panel {
        Panel::Closed => return None,
        Panel::Start => "Start",
        Panel::Previews => "Windows of this app",
        Panel::TaskMenu => "App menu",
        Panel::Windows => "Open windows",
        Panel::TrayApps => "Tray apps",
        Panel::Shortcuts => "Desktop shortcuts",
        Panel::Notifications => "Notifications",
        Panel::Quick => "Quick settings",
        Panel::Network => "Network",
        Panel::Mixer => "Audio mixer",
        #[cfg(target_os = "linux")]
        Panel::Signs => "Devices in use",
        Panel::Calendar => "Calendar",
        Panel::Clipboard => "Clipboard history",
        #[cfg(target_os = "linux")]
        Panel::Emoji => "Emoji and symbols",
        _ => "Options",
    })
}

impl App {
    /// The part of the window that the bar and its panels are placed in.
    pub(super) fn bar_bounds(&self, mut window: Rect) -> Rect {
        if self.mode == Mode::Preview {
            window.min.y += wiz_ui::header::HEIGHT;
        }
        window
    }

    pub(super) fn panel_layout(&self, window: Rect) -> (Rect, Rect) {
        let bounds = self.bar_bounds(window);
        let dock = Dock::of(&self.model.appearance);
        let bar = self.ui.bar_rect(bounds, dock);
        let left = self.model.appearance.left;
        let mut popup = layout(bounds, bar, dock, self.model.panel, left);
        if self.launcher_open() {
            let height = self.ui.launcher_height;
            return (bar, launcher_layout(bounds, bar, dock, height));
        }
        if self.model.panel == Panel::Start {
            let look = self.model.appearance;
            return (bar, surfaces::start_rect(look, bounds, bar, popup));
        }
        if self.model.panel == Panel::TaskMenu
            && let Some(menu) = &self.app_menu
        {
            return (bar, menu.rect(bar, bounds, &self.model.view()));
        }
        if self.model.panel == Panel::Previews
            && let Some(previews) = &self.previews
        {
            return (bar, previews.rect(bar, bounds, &self.model.view()));
        }
        if self.model.panel == Panel::Windows
            && let Some(picker) = &self.window_picker
        {
            return (bar, picker.rect(bar, bounds, &self.model.view()));
        }
        let most = dock.most(bounds, dock.room(bounds, bar, 10.0)).y;
        if self.model.panel == Panel::Quick {
            popup = dock.grow(popup, self.tray.quick_height().min(most));
        }
        if self.model.panel == Panel::Calendar {
            let wanted = self.tray.calendar_height(&self.model.appearance);
            popup = dock.grow(popup, wanted.min(most));
        }
        if self.model.panel == Panel::Notifications && self.model.notifications.many() {
            let height = 576f32.min(most - 10.).max(popup.height());
            popup = dock.grow(popup, height);
        }
        (bar, popup)
    }

    /// Start opens in the middle of the screen.
    pub(super) fn launcher_open(&self) -> bool {
        self.model.panel == Panel::Start
            && self.model.appearance.launcher == model::Launcher::Middle
    }

    pub(crate) fn panel(&mut self, new: Panel) {
        if new != Panel::Settings && !self.settings.open {
            self.model.signin = None;
        }
        if self.model.panel != new {
            self.settings.dismiss_flyout();
            if self.model.panel == Panel::TrayApps {
                self.tray_apps = Default::default();
            }
        }
        let interactive = self.mode.overlay() || self.mode == Mode::Shell;
        if interactive && !self.verify && !self.capture {
            if new == Panel::Closed {
                if let Some((origin, pid)) = self.return_focus.take()
                    && tasks::foreground() == self.host.handle
                    && native::alive(origin, pid)
                {
                    native::focus(origin);
                }
            } else if self.model.panel == Panel::Closed {
                let origin = tasks::foreground();
                if origin != 0 && origin != self.host.handle {
                    self.return_focus = Some((origin, native::owner(origin)));
                }
            }
        }
        if new != Panel::Quick {
            self.tray.quick_closed();
        }
        if new != Panel::Windows {
            self.window_picker = None;
        }
        if new != Panel::TaskMenu {
            self.app_menu = None;
        }
        self.hover
            .dismiss(self.previews.as_ref().map(surfaces::Previews::key));
        if new != Panel::Previews {
            self.previews = None;
        }
        self.model.panel = new;
        self.ui.reset();
        self.model.query("");
        self.opened = Instant::now();
        self.unfocused_start = None;
        if interactive && new != Panel::Closed {
            self.host.conceal(false);
            self.host.raise_without_focus();
        }
        let activate =
            !matches!(new, Panel::Closed | Panel::Previews) && !self.verify && !self.capture;
        if activate
            && !native::focus(self.host.handle)
            && interactive
            && matches!(new, Panel::Start | Panel::Windows | Panel::TaskMenu)
        {
            // Windows can refuse activation while a different application
            // owns the foreground. Leave a clickable menu in that case.
            self.unfocused_start = Some(tasks::foreground());
        }
    }

    pub(crate) fn preview_windows(&mut self, key: String, center_x: f32) {
        self.panel(Panel::Previews);
        self.previews = Some(surfaces::Previews::new(key, center_x));
    }

    pub(super) fn preview_hover(&mut self, ctx: &egui::Context, bar: Rect, popup: Rect) {
        let listens = matches!(self.mode, Mode::Current | Mode::Shell | Mode::Bar);
        if listens && !self.verify && !self.capture {
            crate::clips::follow(self.model.appearance.clipboard_history);
            crate::codes::follow();
        }
        if self.verify
            || self.capture
            || !matches!(self.model.panel, Panel::Closed | Panel::Previews)
        {
            return;
        }
        let current = self.previews.as_ref().map(surfaces::Previews::key);
        if current.is_none() && self.ui.hovered_group.is_none() {
            self.hover = Default::default();
            return;
        }
        let pointer = if self.mode.floating() {
            self.host.pointer(ctx.pixels_per_point())
        } else {
            ctx.pointer_hover_pos()
        };
        let group = self
            .ui
            .hovered_group
            .take()
            .filter(|_| pointer.is_some_and(|p| bar.contains(p)));
        let over = pointer.is_some_and(|p| popup.contains(p));
        let change = self.hover.update(Instant::now(), group, current, over);
        if current.is_some() {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        match change {
            hover::Change::Open(key, center) => self.preview_windows(key, center),
            hover::Change::Close => self.panel(Panel::Closed),
            hover::Change::Wait(delay) => {
                ctx.request_repaint_after(delay);
                return;
            }
            hover::Change::None => return,
        }
        ctx.request_repaint();
    }

    pub(super) fn window_op(&self, op: tasks::ops::Op, id: isize, pid: u32) -> Result<(), String> {
        let task = self
            .model
            .tasks
            .iter()
            .find(|t| t.id == id && t.pid == pid)
            .ok_or("That window is no longer available.")?;
        tasks::ops::apply(op, task)
    }

    pub(super) fn toggle_panel(&mut self, panel: Panel) {
        self.panel(if self.model.panel == panel {
            Panel::Closed
        } else {
            panel
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_launcher_keeps_its_top_and_stays_above_the_bar() {
        use eframe::egui::{Pos2, vec2};
        for (screen, height) in [
            (vec2(1920., 1080.), 560.),
            (vec2(1366., 768.), 560.),
            (vec2(1024., 600.), 560.),
            (vec2(480., 800.), 300.),
        ] {
            let bounds = Rect::from_min_size(Pos2::ZERO, screen);
            let dock = Dock::default();
            let bar = dock.bar(bounds, 0.0);
            let tall = launcher_layout(bounds, bar, dock, height);
            let short = launcher_layout(bounds, bar, dock, 180.);
            assert_eq!(tall.left_top(), short.left_top());
            assert!(tall.bottom() < bar.top(), "{screen:?} {tall:?}");
            assert!(bounds.contains_rect(tall));
            assert_eq!(tall.center().x, screen.x / 2.);
        }
    }
}
