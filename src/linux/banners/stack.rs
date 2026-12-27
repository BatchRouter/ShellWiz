//! The pop-ups on the screen: how many fit, how they come in, move up and are
//! swiped away.
use super::super::server::{self, Banner, Inbox};
use super::{Card, Hit, act, card};
use crate::depth;
use eframe::egui::{self, Context, Id, Order, Rect, Response, Ui, pos2, vec2};
use std::time::{Duration, Instant};
use wiz_ui::motion::{self, Speed};

const WIDTH: f32 = 340.;
const GAP: f32 = 7.;
/// More than this is a wall of text, even where it would fit.
const MOST: usize = 5;
/// The line that says how many more there are.
const MORE_HEIGHT: f32 = 36.;
/// Used until a card has been drawn once.
const GUESS: f32 = 100.;

/// How many of the newest pop-ups fit, with room for the "more" line.
pub(super) fn fit(heights: &[f32], room: f32) -> usize {
    let mut shown = heights.len().min(MOST);
    while shown > 1 {
        let cards: f32 = heights[..shown].iter().map(|h| h + GAP).sum();
        let more = if shown < heights.len() {
            MORE_HEIGHT + GAP
        } else {
            0.
        };
        if cards + more <= room {
            break;
        }
        shown -= 1;
    }
    shown
}

/// Whether letting go here throws the pop-up away. A quick flick is enough, and
/// one that is on its way back stays.
pub(super) fn thrown(drag: f32, speed: f32, width: f32) -> bool {
    let onward = speed * drag.signum();
    (drag.abs() > width / 3. && onward > -FLICK) || (drag.abs() > 12. && onward > FLICK)
}

/// In points for a second.
const FLICK: f32 = 700.;

/// Counts down the time of the pop-ups and returns those that are over. The
/// time stands still while the pointer is on them, so none of them moves away.
pub(super) fn count(inbox: &mut Inbox, now: Instant, held: bool) -> (Vec<u32>, Option<Duration>) {
    let mut over = Vec::new();
    let mut next: Option<Duration> = None;
    for note in &mut inbox.notes {
        let id = note.id;
        let Some(banner) = &mut note.banner else {
            continue;
        };
        let counted = banner.counted.replace(now);
        let Some(left) = &mut banner.left else {
            continue;
        };
        if held {
            continue;
        }
        if let Some(counted) = counted {
            *left = left.saturating_sub(now - counted);
        }
        if left.is_zero() {
            over.push(id);
        } else {
            next = Some(next.map_or(*left, |next| next.min(*left)));
        }
    }
    (over, next)
}

fn swipe_key(id: u32, lets_go: u32) -> Id {
    Id::new(("banner-swipe", id, lets_go))
}

/// Where the pop-up is sideways. `true` once a thrown one has left.
fn sideways(ctx: &Context, id: u32, banner: &mut Banner, width: f32) -> (f32, bool) {
    if banner.grabbed || banner.lets_go == 0 {
        return (banner.drag, false);
    }
    let to = if banner.away {
        (width + 24.).copysign(banner.drag)
    } else {
        0.
    };
    let at = crate::motion::spring(ctx, swipe_key(id, banner.lets_go), vec2(to, 0.)).x;
    if !banner.away {
        // Grabbing it again goes on from where it is.
        banner.drag = at;
    }
    (at, banner.away && at.abs() >= width)
}

/// What the person does with a card. Returns whether it was thrown away with
/// nothing left to move.
fn swipe(ctx: &Context, response: &Response, id: u32, banner: &mut Banner, width: f32) -> bool {
    if response.drag_started() {
        banner.grabbed = true;
        banner.from = banner.drag;
    }
    if let Some(delta) = response.total_drag_delta() {
        banner.drag = banner.from + delta.x;
        ctx.request_repaint();
    }
    if !response.drag_stopped() {
        return false;
    }
    banner.grabbed = false;
    let speed = ctx.input(|input| input.pointer.velocity().x);
    banner.away = thrown(banner.drag, speed, width);
    banner.lets_go += 1;
    crate::motion::hold(ctx, swipe_key(id, banner.lets_go), vec2(banner.drag, 0.));
    ctx.request_repaint();
    banner.away && !motion::on(ctx)
}

/// One floating piece at a place we choose. Returns where it is.
fn floating<R>(
    ctx: &Context,
    id: Id,
    at: egui::Pos2,
    width: f32,
    contents: impl FnOnce(&mut Ui) -> R,
) -> (R, Rect) {
    let shown = egui::Area::new(id)
        .order(Order::Foreground)
        .fixed_pos(at)
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_width(width);
            contents(ui)
        });
    (shown.inner, shown.response.rect)
}

#[derive(Default)]
struct Drawn {
    space: Option<Rect>,
    held: bool,
    chosen: Option<(u32, Hit)>,
}

impl Drawn {
    fn take(&mut self, ctx: &Context, rect: Rect) {
        self.space = Some(self.space.map_or(rect, |space| space.union(rect)));
        self.held |= ctx.input(|i| i.pointer.latest_pos().is_some_and(|at| rect.contains(at)));
    }
}

/// The cards from the taskbar up, the newest first, and the "more" line.
fn draw(ctx: &Context, area: Rect, inbox: &mut Inbox, shown: &[u32]) -> Drawn {
    let width = WIDTH.min(area.width() - 24.);
    let heights: Vec<f32> = shown
        .iter()
        .filter_map(|&id| inbox.notes.iter().find(|n| n.id == id)?.banner)
        .map(|b| if b.height > 0. { b.height } else { GUESS })
        .collect();
    let count = fit(&heights, area.height() - 20.);
    let p = wiz_ui::palette(ctx);
    let mut bottom = area.bottom() - 10.;
    let mut drawn = Drawn::default();
    for &id in &shown[..count] {
        let Some(note) = inbox.notes.iter_mut().find(|n| n.id == id) else {
            continue;
        };
        let Some(mut banner) = note.banner else {
            continue;
        };
        // Read once, when it comes.
        let said = [note.app.as_str(), &note.title, &note.body];
        let said: Vec<_> = said.into_iter().filter(|part| !part.is_empty()).collect();
        crate::access::say(ctx, ("popup", id), &said.join(". "));
        let height = if banner.height > 0. {
            banner.height
        } else {
            GUESS
        };
        let slide = Id::new(("banner-in", id));
        if !banner.shown {
            banner.shown = true;
            motion::number(ctx, slide, 1., Speed::Large);
        }
        let coming = motion::number(ctx, slide, 0., Speed::Large);
        let y = motion::number(ctx, ("banner-up", id), bottom, Speed::Panel);
        let (off, gone) = sideways(ctx, id, &mut banner, width);
        let left = area.right() - 12. - width + coming * (width + 12.) + off;
        let faded = 1. - (off.abs() / width).min(1.) * 0.7;
        let mut view: Card = card(note, ctx, false);
        let (result, rect) = floating(
            ctx,
            Id::new(("shellwiz-banner", id)),
            pos2(left, y - height),
            width,
            |ui| {
                ui.multiply_opacity(faded);
                let under = ui.painter().add(egui::Shape::Noop);
                let shown = view.show(ui, width, egui::Color32::TRANSPARENT);
                let back = depth::background(ctx, shown.1.rect, 12, p.panel);
                ui.painter().set(under, back);
                shown
            },
        );
        let (hit, response) = result;
        if (rect.height() - banner.height).abs() > 0.5 {
            banner.height = rect.height();
            ctx.request_discard("A pop-up got its height");
        }
        drawn.take(ctx, rect);
        drawn.held |= banner.grabbed;
        let thrown_now = swipe(ctx, &response, id, &mut banner, width);
        if let Some(hit) = hit {
            drawn.chosen = Some((id, hit));
        } else if gone || thrown_now {
            drawn.chosen = Some((id, Hit::Dismiss));
        }
        note.banner = Some(banner);
        bottom -= banner.height + GAP;
    }
    let waiting = shown.len() - count;
    if waiting > 0 {
        let (clicked, rect) = floating(
            ctx,
            Id::new("shellwiz-banners-more"),
            pos2(area.right() - 12. - width, bottom - MORE_HEIGHT),
            width,
            |ui| {
                let under = ui.painter().add(egui::Shape::Noop);
                let button = egui::Button::new(format!("+{waiting} more"))
                    .fill(egui::Color32::TRANSPARENT)
                    .stroke(egui::Stroke::new(1.0_f32, p.line))
                    .corner_radius(12);
                let button = ui.add_sized(vec2(width, MORE_HEIGHT), button);
                let back = depth::background(ctx, button.rect, 12, p.panel);
                ui.painter().set(under, back);
                button.clicked()
            },
        );
        drawn.take(ctx, rect);
        inbox.more_asked |= clicked && !ctx.will_discard();
    }
    drawn
}

/// Draws the current pop-ups in the bottom right of `area`, above the taskbar.
/// Returns the space used, which must be part of the window's clickable region.
pub fn banners(ctx: &Context, area: Rect) -> Option<Rect> {
    let mut inbox = server::inbox();
    // The open history already shows everything.
    let pass = ctx.cumulative_pass_nr();
    let history = inbox.panel_pass.is_some_and(|at| pass <= at + 1);
    let held = std::mem::take(&mut inbox.held);
    let (mut over, next) = count(&mut inbox, Instant::now(), held);
    if history {
        over = inbox
            .notes
            .iter()
            .filter(|n| n.banner.is_some())
            .map(|n| n.id)
            .collect();
    }
    for id in over {
        server::send(inbox.retire(id));
    }
    if let Some(next) = next {
        ctx.request_repaint_after(next);
    }
    let shown: Vec<u32> = inbox
        .notes
        .iter()
        .filter(|n| n.banner.is_some())
        .map(|n| n.id)
        .collect();
    if shown.is_empty() {
        return None;
    }
    let drawn = draw(ctx, area, &mut inbox, &shown);
    inbox.held = drawn.held;
    // The time starts again when the pointer has left.
    if held && !drawn.held {
        ctx.request_repaint();
    }
    if let Some((id, hit)) = drawn.chosen
        && !ctx.will_discard()
    {
        server::send(act(&mut inbox, id, hit));
        ctx.request_repaint();
    }
    drawn.space
}
