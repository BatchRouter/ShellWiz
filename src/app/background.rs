//! Keeps the taskbar and the wallpaper behind it in step.
use super::*;

/// The accent that is drawn with now.
fn accent() -> [u8; 3] {
    let [r, g, b, _] = crate::desktop::colors().accent.to_array();
    [r, g, b]
}

impl App {
    /// Keeps the taskbar's settings and the wallpaper process in step.
    #[cfg(target_os = "linux")]
    pub(super) fn handle_background(&mut self, ctx: &egui::Context) {
        if self.mode.background() {
            self.host.cover_desktop();
            if self.desktop.as_ref().is_some_and(|desktop| desktop.ready()) {
                self.host.cover_other_desktops();
            }
            if let Some(look) = native::desktop_look() {
                self.model.theme = self.model.appearance.apply_wallpaper_message(look);
            }
        } else if self.mode == Mode::Current && !self.verify && !self.capture {
            native::set_desktop_look(self.model.appearance.wallpaper_message(self.model.theme));
            app_theme::follow(wiz_ui::theme::selected(ctx), wiz_ui::theme::look(ctx));
            crate::pointer::follow(accent());
            if session::own() && self.host.placed() {
                session::ready();
                crate::night_light::start(ctx);
            }
        }
    }

    #[cfg(windows)]
    pub(super) fn handle_background(&mut self, ctx: &egui::Context) {
        if matches!(self.mode, Mode::Current | Mode::Shell) && !self.verify && !self.capture {
            crate::pointer::follow(accent());
        }
        if let Mode::Backdrop(hwnd, pid) = self.mode {
            if !native::alive(hwnd, pid) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            if !self.ready && self.desktop.as_ref().is_some_and(|d| d.loaded()) && self.model.loaded
            {
                self.ready = true;
                native::wallpaper_ready(hwnd, self.host.handle);
                log("Wallpaper rendered and shortcuts ready");
            }
        }
        if self.mode == Mode::Shell {
            let candidate = native::wallpaper_window();
            // In standalone mode the controller starts both UI processes and
            // independently validates the shell window against its child handle.
            if self.backdrop_pid == 0 && candidate != 0 && candidate == native::shell_window() {
                self.backdrop_pid = native::owner(candidate);
            }
            if candidate != 0 && native::alive(candidate, self.backdrop_pid) {
                self.backdrop = candidate;
            }
            if self.backdrop != 0 && !native::alive(self.backdrop, self.backdrop_pid) {
                log("The wallpaper closed unexpectedly, leaving the independent desktop.");
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            if !self.ready
                && self.backdrop != 0
                && self.model.loaded
                && self.started.elapsed() > Duration::from_millis(450)
            {
                if native::shell_window() != self.backdrop {
                    log("Desktop registration was lost before startup.");
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                if let Err(e) = session::signal_ready() {
                    log(&e);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                self.ready = true;
                self.check.reset_clock();
                log("Shell ready on independent desktop");
            }
            let wallpaper = self.model.appearance.wallpaper_message(self.model.theme);
            if self.backdrop != 0 && self.last_wallpaper != Some(wallpaper) {
                native::notify(self.backdrop, wallpaper);
                self.last_wallpaper = Some(wallpaper);
            }
            if !self.ready && self.started.elapsed() > Duration::from_secs(22) {
                log("Timeout while waiting for the wallpaper and app catalog.");
                std::process::exit(2)
            }
        }
    }
}
