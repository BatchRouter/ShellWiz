//! Alt+Tab and the overview of all windows, in a window of their own.
use super::*;
use crate::{
    surfaces::switcher::{Item, Step, Switcher, TITLE, Wish, Workspaces},
    wm::{self, ours},
};

/// Every open window, with the last used one first.
fn items() -> Vec<Item> {
    let windows = wm::get();
    let mut all = windows.windows();
    let stack = windows.stack();
    // Higher means used later. One that is not known goes last.
    let height = |id: isize| stack.iter().position(|other| *other == id);
    all.sort_by_key(|window| std::cmp::Reverse(height(window.id)));
    all.into_iter()
        .map(|window| Item {
            id: window.id,
            pid: window.pid,
            app: window.app_id.to_lowercase(),
            workspace: window.workspace,
        })
        .collect()
}

fn workspaces() -> Workspaces {
    let (now, count) = wm::get().workspaces();
    Workspaces { now, count }
}

impl App {
    /// Takes in the keys that were pressed since the last frame.
    pub(super) fn switch_windows(&mut self, ctx: &egui::Context) {
        if let Some((id, part)) = ours::get().and_then(ours::Ours::next_snapped) {
            self.offer_beside(id, part);
        }
        while let Some(step) = ours::next_step() {
            self.switch_step(ctx, step);
        }
        let Some(mut switcher) = self.switcher.take() else {
            return;
        };
        let spaces = workspaces();
        switcher.follow(&items(), spaces);
        if switcher.finished() {
            return;
        }
        if !switcher.visible() {
            ctx.request_repaint_after(Duration::from_millis(20));
            self.switcher = Some(switcher);
            return;
        }
        let wish = self.show_switcher(ctx, &mut switcher, spaces);
        if !switcher.finished() {
            self.switcher = Some(switcher);
        }
        if let Some(wish) = wish {
            self.grant(ctx, wish);
        }
    }

    /// Offers the other windows for the side that `id` leaves free.
    pub(super) fn offer_beside(&mut self, id: isize, part: snap::Command) {
        if self.model.appearance.snap_assist && self.switcher.is_none() {
            self.switcher = Switcher::beside(id, part, items(), workspaces());
        }
    }

    /// All windows and workspaces, or away with them.
    pub(super) fn show_overview(&mut self, ctx: &egui::Context) {
        let step = match self.switcher {
            Some(_) => Step::Cancel,
            None => Step::Overview,
        };
        self.switch_step(ctx, step);
    }

    fn switch_step(&mut self, ctx: &egui::Context, step: Step) {
        let wish = match &mut self.switcher {
            Some(switcher) => switcher.step(step),
            None => {
                self.panel(Panel::Closed);
                self.switcher = Switcher::new(step, items(), wm::get().active(), workspaces());
                None
            }
        };
        if let Some(wish) = wish {
            self.grant(ctx, wish);
        }
        ctx.request_repaint();
    }

    fn show_switcher(
        &mut self,
        ctx: &egui::Context,
        switcher: &mut Switcher,
        spaces: Workspaces,
    ) -> Option<Wish> {
        let [left, top, right, bottom] = wm::get().work_area().map(|side| side as f32);
        let scale = ctx.pixels_per_point();
        let screen = Rect::from_min_max(pos2(left, top), pos2(right, bottom)) / scale;
        let place = switcher.rect(screen);
        let builder = egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top()
            // On X11 it is no window to choose, neither here nor in a panel.
            .with_window_type(egui::X11WindowType::Utility)
            .with_active(switcher.takes_keys())
            .with_position(place.min)
            .with_inner_size(place.size());
        if switcher.moved_to(place) {
            native::dress_panel(TITLE, place * scale);
        }
        let view = self.model.view();
        let id = egui::ViewportId::from_hash_of(TITLE);
        ctx.show_viewport_immediate(id, builder, |ui, _| {
            crate::access::window(ui.ctx(), "Window switcher");
            let area = ui.max_rect();
            let mut pane = region(ui, area, "switcher");
            let wish = crate::depth::elsewhere((place * scale).min, || {
                switcher.show(&mut pane, &view, spaces)
            });
            let focused = ui.input(|input| input.viewport().focused) == Some(true);
            if let Some(since) = switcher.watch_focus(focused) {
                crate::access::ask_for_keys(ui.ctx(), since);
            }
            wish
        })
    }

    fn grant(&mut self, ctx: &egui::Context, wish: Wish) {
        let windows = wm::get();
        let done = match wish {
            Wish::Window(op, id, pid) => {
                self.action(Action::WindowOp(op, id, pid), ctx);
                Ok(())
            }
            Wish::Workspace(number) => windows.show_workspace(number),
            Wish::Workspaces(count) => windows.set_workspaces(count),
            Wish::Move(id, number) => windows.move_to(id, Some(number)),
            Wish::Place(id, part) => windows
                .snap(id, part)
                .and_then(|()| windows.apply(tasks::ops::Op::Activate, id)),
            Wish::Search(text) => {
                self.panel(Panel::Start);
                self.ui.search_for(text);
                Ok(())
            }
        };
        if let Err(error) = done {
            self.model.message(error);
        }
        ctx.request_repaint();
    }
}
