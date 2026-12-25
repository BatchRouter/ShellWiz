//! The mark on the chosen result, and how rows move to their places.
use super::super::*;
use eframe::egui::Context;
use std::collections::HashMap;
use wiz_ui::motion::{self, Speed};

/// Which result the person chose. Rows are known by their entry, so that the
/// mark stays on it when the results change.
#[derive(Clone, Copy, Default)]
pub(super) struct Mark {
    pub(super) chosen: Option<Id>,
    /// Whether a row had the mark in the last frame.
    pub(super) marked: bool,
    /// The chosen row may have left the sight.
    pub(super) follow: bool,
}

pub(super) fn mark_id() -> Id {
    Id::new("marked result")
}

pub(super) fn mark(ctx: &Context) -> Mark {
    ctx.data(|data| data.get_temp(mark_id()))
        .unwrap_or_default()
}

/// Called with every result as it is drawn at `area`. Whether to bring it into
/// sight.
pub(in crate::surfaces) fn drawn(
    ui: &Ui,
    key: Id,
    area: Rect,
    marked: bool,
    by_keys: bool,
) -> bool {
    let mut mark = mark(ui.ctx());
    mark.marked |= marked;
    // Rows that glide under a pointer that rests are not pointed at.
    let moved = |event: &egui::Event| matches!(event, egui::Event::PointerMoved(_));
    let pointed =
        ui.input(|input| input.events.iter().any(moved)) && ui.rect_contains_pointer(area);
    if pointed || (marked && by_keys) {
        if mark.chosen != Some(key) && !marked {
            ui.ctx().request_repaint();
        }
        mark.chosen = Some(key);
    }
    let follow = marked && std::mem::take(&mut mark.follow);
    ui.data_mut(|data| data.insert_temp(mark_id(), mark));
    follow
}

#[derive(Clone, Default)]
struct Rows {
    pass: u64,
    /// The rows of the last frame and of this one, each with the number of its
    /// arrival, so that one that returns does not come from where it was.
    before: HashMap<Id, u32>,
    now: HashMap<Id, u32>,
    arrivals: u32,
}

/// Where to draw a result whose place is `top`, counted from the top of the
/// list, and how much of it has come in.
pub(in crate::surfaces) fn glide(ctx: &Context, key: Id, top: f32) -> (f32, f32) {
    let pass = ctx.cumulative_pass_nr();
    let id = Id::new("result rows");
    let arrival = ctx.data_mut(|data| {
        let rows = data.get_temp_mut_or_default::<Rows>(id);
        if rows.pass != pass {
            let now = std::mem::take(&mut rows.now);
            rows.before = if rows.pass + 1 == pass {
                now
            } else {
                HashMap::new()
            };
            rows.pass = pass;
        }
        let known = rows.before.get(&key).copied();
        let arrival = known.unwrap_or_else(|| {
            rows.arrivals += 1;
            rows.arrivals
        });
        rows.now.insert(key, arrival);
        (arrival, known.is_none(), rows.before.is_empty())
    });
    let (arrival, new, first) = arrival;
    let id = ("result row", arrival);
    if new {
        // The first results do not move in.
        motion::enter(ctx, id, first);
    }
    let place = motion::number(ctx, id, top, Speed::Panel);
    (place, motion::enter(ctx, id, true))
}
