//! The bar slides off the screen edge and back.
use super::*;
use crate::{
    bar_hide::{self, STRIP, Seen},
    model::HideBar,
};
use std::time::Duration;
use wiz_ui::motion;

impl Surfaces {
    /// Where the bar is drawn now, lower while it hides, and whether only its
    /// edge is left.
    pub(super) fn slid(&mut self, ui: &Ui, data: &View<'_>) -> (Rect, bool) {
        let whole = ui.max_rect();
        // Windows keeps the bar in its own way, so the option is not there.
        let mode = if cfg!(windows) {
            HideBar::Never
        } else {
            data.appearance.hide_bar
        };
        let (pointer, down, now) = ui.input(|input| {
            let pointer = &input.pointer;
            (pointer.latest_pos(), pointer.any_down(), input.time)
        });
        let seen = Seen {
            mode,
            above: pointer
                .filter(|point| whole.x_range().contains(point.x))
                .map(|point| whole.bottom() - point.y),
            held: data.panel != Panel::Closed
                || self.moves.drag.moving()
                || self.shelf.moving()
                || down
                || crate::bar_keys::shown()
                || bar_hide::attention()
                || (data.appearance.icon_counts && badges::urgent()),
            covered: bar_hide::covered(),
        };
        if let Some(wait) = self.hider.update(seen, whole.height(), now) {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(wait));
        }
        let away = whole.height() - STRIP;
        let goal = if self.hider.hidden() { away } else { 0.0 };
        let drop = motion::number(ui.ctx(), "bar drop", goal, motion::Speed::Large);
        bar_hide::drawn(whole.height() - drop, mode != HideBar::Never);
        (whole.translate(vec2(0.0, drop)), drop >= away - 0.5)
    }
}
