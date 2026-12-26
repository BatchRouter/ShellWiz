//! The menu of a title bar that our window manager draws, in a window of its own.
use super::*;
use crate::{
    surfaces::window_menu::{State, TITLE, WindowMenu, Wish},
    wm::{self, ours},
};

impl App {
    /// Opens the menu that was asked for since the last frame, and shows it.
    pub(super) fn show_window_menu(&mut self, ctx: &egui::Context) {
        let Some(windows) = ours::get() else { return };
        if let Some(menu) = windows.next_menu() {
            // The same button closes it again.
            let again = self
                .window_menu
                .as_ref()
                .is_some_and(|open| open.id == menu.id);
            let at = pos2(menu.at[0] as f32, menu.at[1] as f32) / ctx.pixels_per_point();
            self.panel(Panel::Closed);
            self.window_menu =
                (!again || menu.layouts).then(|| WindowMenu::new(menu.id, at, menu.layouts));
        }
        let Some(mut menu) = self.window_menu.take() else {
            return;
        };
        let Some(state) = windows.menu_state(menu.id) else {
            return;
        };
        let wish = self.draw_window_menu(ctx, &mut menu, state);
        let Some(wish) = wish else {
            self.window_menu = Some(menu);
            return;
        };
        ctx.request_repaint();
        let id = menu.id;
        let done = match wish {
            Wish::Window(op) => wm::get().apply(op, id),
            Wish::Snap(command) => wm::get().snap(id, command),
            Wish::OnTop(on) => windows.keep_on_top(id, on),
            Wish::Solid(percent) => windows.make_solid(id, percent),
            Wish::MoveTo(workspace) => wm::get().move_to(id, workspace),
            Wish::Keep(on) => {
                self.keep_window(ctx, id, on);
                Ok(())
            }
            Wish::Dismiss => Ok(()),
        };
        if let Err(error) = done {
            self.model.message(error);
        }
    }

    fn draw_window_menu(
        &mut self,
        ctx: &egui::Context,
        menu: &mut WindowMenu,
        state: State,
    ) -> Option<Wish> {
        let scale = ctx.pixels_per_point();
        let [left, top, right, bottom] = ours::get()?.area_of(menu.id)?.map(|side| side as f32);
        let screen = Rect::from_min_max(pos2(left, top), pos2(right, bottom)) / scale;
        let place = menu.rect(screen, state);
        let builder = egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top()
            .with_active(true)
            .with_position(place.min)
            .with_inner_size(place.size());
        if menu.moved_to(place) {
            native::dress_panel(TITLE, place * scale);
        }
        ctx.show_viewport_immediate(menu.window, builder, |ui, _| {
            crate::access::window(ui.ctx(), "Window menu");
            let focused = ui.input(|input| input.viewport().focused) == Some(true);
            menu.shown |= focused;
            let wish = crate::depth::elsewhere((place * scale).min, || menu.show(ui, state));
            // A click anywhere else takes the keyboard away.
            wish.or_else(|| (menu.shown && !focused).then_some(Wish::Dismiss))
        })
    }
}
