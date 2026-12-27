//! The keyboard on the desktop. The taskbar puts the open windows away and calls,
//! and the desktop, a program of its own, takes the keyboard. Escape there brings
//! the windows back.
use super::*;

/// A window that is put away can hand the keyboard on a little later.
const TRY_AGAIN: Duration = Duration::from_millis(100);
const GIVE_UP: Duration = Duration::from_secs(1);

#[derive(Default)]
pub enum Visit {
    #[default]
    None,
    /// Called at this time, and the keyboard is not here yet.
    Coming(Instant),
    Here,
}

impl App {
    pub(super) fn call_desktop(&mut self, ctx: &egui::Context) {
        self.panel(Panel::Closed);
        if self.model.tasks.iter().any(|task| !task.minimized) {
            self.action(Action::MinimizeAll, ctx);
        }
        native::call_desktop();
    }

    pub(super) fn answer_call(&mut self, ctx: &egui::Context) {
        let Some(desktop) = &mut self.desktop else {
            return;
        };
        if desktop.icons.called(native::desktop_calls()) {
            self.visit = Visit::Coming(Instant::now());
        }
        let (focused, clicked) = ctx.input(|input| (input.focused, input.pointer.any_pressed()));
        self.visit = match std::mem::take(&mut self.visit) {
            Visit::Coming(_) if focused => Visit::Here,
            Visit::Coming(since) if since.elapsed() < GIVE_UP => {
                self.host.take_keyboard();
                ctx.request_repaint_after(TRY_AGAIN);
                Visit::Coming(since)
            }
            Visit::Here if focused && !clicked => Visit::Here,
            _ => Visit::None,
        };
    }

    /// Escape was pressed on the desktop with no menu or name field open.
    pub(super) fn leave_desktop(&mut self) {
        if matches!(std::mem::take(&mut self.visit), Visit::Here) {
            crate::current::forward(crate::bars::SHOW_DESKTOP);
        }
    }
}
