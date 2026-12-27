//! The bar slides off the screen edge and back.
use super::*;
use crate::{
    bar_edge::Dock,
    bar_hide::{self, STRIP, Seen},
    model::HideBar,
};
use std::time::Duration;
use wiz_ui::motion;

impl Surfaces {
    /// How far the bar has left the screen at its edge while it hides, and
    /// whether only its edge is left. `ui` has the strip of the screen edge.
    pub(super) fn slid(&mut self, ui: &Ui, data: &View<'_>) -> (f32, bool) {
        let band = ui.max_rect();
        let dock = Dock::of(&data.appearance);
        let bar = self.bar_rect(band, dock);
        let mode = hide_mode(data);
        let (pointer, down, now) = ui.input(|input| {
            let pointer = &input.pointer;
            (pointer.latest_pos(), pointer.any_down(), input.time)
        });
        let seen = Seen {
            mode,
            above: pointer
                .filter(|&point| (dock.start(bar)..=dock.end(bar)).contains(&dock.along(point)))
                .map(|point| dock.inward(band, point)),
            held: data.panel != Panel::Closed
                || self.moves.drag.moving()
                || self.shelf.moving()
                || down
                || crate::bar_keys::shown()
                || bar_hide::attention()
                || (data.appearance.icon_counts && badges::urgent()),
            covered: bar_hide::covered(),
        };
        if bar_hide::take_summons() {
            self.hider.summon(now);
        }
        if let Some(wait) = self.hider.update(seen, dock.depth(), now) {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(wait));
        }
        bar_hide::note_hidden(self.hider.hidden());
        let away = dock.depth() - STRIP;
        let goal = if self.hider.hidden() { away } else { 0.0 };
        let drop = motion::number(ui.ctx(), "bar drop", goal, motion::Speed::Large);
        (drop, drop >= away - 0.5)
    }
}

/// Windows keeps the bar in its own way, so the option is not there.
pub(super) fn hide_mode(data: &View<'_>) -> HideBar {
    if cfg!(windows) {
        HideBar::Never
    } else {
        data.appearance.hide_bar
    }
}
