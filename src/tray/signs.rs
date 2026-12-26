//! Signs left of the tray that are only there while they have something to say:
//! a drive that can be pulled out, and a microphone, camera or screen in use.
use super::{colors, draw_surface};
use crate::bar_edge::Dock;
use crate::model::{Action, Appearance};
use crate::pages::disks::shared::Disks;
use crate::pages::permissions::shared::{Kind, Use};
use eframe::egui::{
    self, Context, Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui,
    UiBuilder, WidgetInfo, WidgetType, pos2, vec2,
};
use std::sync::{Mutex, MutexGuard, OnceLock};
use wiz_ui::fonts;

mod drives;
mod film;
mod recorders;
mod system;
mod trial;
mod used;

pub const WIDTH: f32 = 340.;
const SLOT: f32 = 32.;

/// What the panel shows.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
enum Shown {
    #[default]
    Drives,
    Uses,
}

#[derive(Default)]
struct State {
    disks: Option<Disks>,
    sticks: Vec<drives::Stick>,
    uses: Vec<Use>,
    muted: bool,
    /// The drive that is being worked on.
    busy: Option<String>,
    message: Option<String>,
    shown: Shown,
    open: bool,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    let state = STATE.get_or_init(Default::default);
    state.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sign {
    Use(Kind),
    Drive,
}

fn signs(state: &State, look: &Appearance) -> Vec<Sign> {
    let mut signs: Vec<Sign> = used::KINDS
        .into_iter()
        .filter(|&kind| look.use_sign && state.uses.iter().any(|used| used.kind == kind))
        .map(Sign::Use)
        .collect();
    // Stays while its panel is open, to say that the drive can be pulled out.
    let saying = state.open && state.shown == Shown::Drives;
    if look.drive_sign && (!state.sticks.is_empty() || saying) {
        signs.push(Sign::Drive);
    }
    signs
}

/// The room the signs take. Also starts and stops what they are read from.
pub fn width(ctx: &Context, look: &Appearance) -> f32 {
    // Unit tests must not ask the computer they run on.
    if !cfg!(test) {
        system::drives(ctx, look.drive_sign);
        system::recorders(ctx, look.use_sign);
        film::watch(ctx);
    }
    signs(&state(), look).len() as f32 * SLOT
        + film::width(Dock::of(look))
        + trial::width(Dock::of(look))
}

/// Draws them so that the last one ends at `end` along the bar, with their
/// middle at `middle` across it.
pub fn show(ui: &mut Ui, look: &Appearance, end: f32, middle: f32, open: bool) -> Option<Action> {
    let dock = Dock::of(look);
    let mut state = state();
    state.open = open;
    let signs = signs(&state, look);
    let mut action = None;
    let mut along = end - signs.len() as f32 * SLOT;
    film::show(ui, dock, along, middle);
    trial::show(ui, dock, along - film::width(dock), middle);
    for (at, sign) in signs.into_iter().enumerate() {
        let rect = if dock.vertical() {
            Rect::from_min_size(pos2(middle - 17., along), vec2(34., SLOT - 2.))
        } else {
            Rect::from_min_size(pos2(along, middle - 17.), vec2(SLOT - 2., 34.))
        };
        along += SLOT;
        let (label, shown) = match sign {
            Sign::Drive => ("Drives that can be removed".to_owned(), Shown::Drives),
            Sign::Use(kind) => {
                let title = used::title(kind, state.muted);
                let apps = used::apps(&state.uses, kind);
                (format!("{title}: {apps}"), Shown::Uses)
            }
        };
        let response = ui.interact(rect, ui.id().with(("sign", at)), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &label));
        let selected = open && state.shown == shown;
        if selected || response.hovered() || response.has_focus() {
            ui.painter().rect_filled(rect, 7., colors().surface);
        }
        paint(ui.painter(), rect.center(), sign, state.muted);
        if dock.tip(response, label).clicked() {
            let other = open && state.shown != shown;
            state.shown = shown;
            state.message = None;
            if !other {
                action = Some(Action::Signs);
            }
            if shown == Shown::Drives {
                // Free space changes without a word from the service.
                system::refresh();
            }
        }
    }
    action
}

fn paint(painter: &Painter, center: Pos2, sign: Sign, muted: bool) {
    let p = colors();
    let color = match sign {
        Sign::Drive => p.text,
        Sign::Use(Kind::Microphone) if muted => p.muted,
        Sign::Use(_) => super::colors().warning,
    };
    let stroke = Stroke::new(1.5_f32, color);
    let at = |x: f32, y: f32| center + vec2(x, y);
    let area = |left, top, right, bottom| Rect::from_min_max(at(left, top), at(right, bottom));
    let outline = |rect, round: f32| {
        painter.rect_stroke(rect, round, stroke, StrokeKind::Middle);
    };
    match sign {
        Sign::Drive => {
            outline(area(-4.5, -2., 4.5, 8.), 2.);
            outline(area(-3., -7.5, 3., -2.), 0.5);
        }
        Sign::Use(Kind::Microphone) => {
            outline(area(-3., -8., 3., 2.), 3.);
            painter.add(Shape::line(
                vec![
                    at(-6., -1.),
                    at(-4., 3.5),
                    at(0., 5.),
                    at(4., 3.5),
                    at(6., -1.),
                ],
                stroke,
            ));
            painter.line_segment([at(0., 5.), at(0., 8.)], stroke);
            if muted {
                painter.line_segment([at(-7., -7.), at(7., 7.)], stroke);
            }
        }
        Sign::Use(Kind::Camera) => {
            outline(area(-8., -5., 2., 5.), 2.);
            painter.add(Shape::closed_line(
                vec![at(2., -1.5), at(8., -4.5), at(8., 4.5), at(2., 1.5)],
                stroke,
            ));
        }
        Sign::Use(_) => {
            outline(area(-8., -6.5, 8., 4.5), 2.);
            painter.line_segment([at(-4., 8.), at(4., 8.)], stroke);
            painter.circle_filled(at(0., -1.), 2.5, color);
        }
    }
}

/// A drive or the microphone with its buttons, and a row without any.
const ROW: f32 = 102.;
const SHORT_ROW: f32 = 66.;

pub fn height() -> f32 {
    let state = state();
    let rows: f32 = match state.shown {
        Shown::Drives => state.sticks.len() as f32 * ROW,
        Shown::Uses => used::KINDS
            .into_iter()
            .filter(|&kind| state.uses.iter().any(|used| used.kind == kind))
            .map(|kind| {
                if kind == Kind::Microphone {
                    ROW
                } else {
                    SHORT_ROW
                }
            })
            .sum(),
    };
    let said = if state.message.is_some() || rows == 0. {
        48.
    } else {
        0.
    };
    60. + rows + said
}

fn words(ui: &mut Ui, text: &str) {
    let color = colors().muted;
    ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
}

fn name(ui: &mut Ui, text: &str) {
    let text = fonts::weight(ui.ctx(), text, fonts::LABEL).color(colors().text);
    ui.add(egui::Label::new(text).truncate());
}

fn button(ui: &mut Ui, label: &str, on: bool) -> Response {
    ui.add_enabled(on, egui::Button::new(label))
}

/// What was pressed. It is done after the lock is let go, because it takes
/// the lock itself.
enum Press {
    Open(drives::Stick),
    Remove(drives::Stick),
    Mute(bool),
}

pub fn panel(ui: &mut Ui) -> Option<Action> {
    let surface = ui.max_rect();
    draw_surface(ui.painter(), surface, surface.bottom());
    let inside = surface.shrink2(vec2(18., 14.));
    let mut pressed = None;
    let state = state();
    ui.scope_builder(UiBuilder::new().max_rect(inside), |ui| {
        ui.set_width(inside.width());
        let title = match state.shown {
            Shown::Drives => "Removable drives",
            Shown::Uses => "In use now",
        };
        name(ui, title);
        ui.add_space(8.);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                match state.shown {
                    Shown::Drives => drive_rows(ui, &state, &mut pressed),
                    Shown::Uses => use_rows(ui, &state, &mut pressed),
                }
                if let Some(message) = &state.message {
                    words(ui, message);
                }
            });
    });
    drop(state);
    match pressed {
        Some(Press::Open(stick)) => system::open(ui.ctx(), &stick),
        Some(Press::Remove(stick)) => system::remove(ui.ctx(), &stick),
        Some(Press::Mute(on)) => system::mute(ui.ctx(), on),
        None => {}
    }
    None
}

fn drive_rows(ui: &mut Ui, state: &State, pressed: &mut Option<Press>) {
    if state.sticks.is_empty() && state.message.is_none() {
        words(ui, "No drive is connected.");
    }
    for stick in &state.sticks {
        ui.push_id(&stick.id, |ui| {
            name(ui, &stick.name);
            let working = state.busy.as_deref() == Some(&stick.id);
            let detail = if working {
                "Working".to_owned()
            } else {
                stick.detail()
            };
            words(ui, &detail);
            ui.horizontal(|ui| {
                let free = state.busy.is_none();
                if stick.opens() && button(ui, "Open", free).clicked() {
                    *pressed = Some(Press::Open(stick.clone()));
                }
                if button(ui, "Remove safely", free).clicked() {
                    *pressed = Some(Press::Remove(stick.clone()));
                }
            });
        });
        ui.add_space(12.);
    }
}

fn use_rows(ui: &mut Ui, state: &State, pressed: &mut Option<Press>) {
    let mut any = false;
    for kind in used::KINDS {
        let apps = used::apps(&state.uses, kind);
        if apps.is_empty() {
            continue;
        }
        any = true;
        name(ui, used::title(kind, state.muted));
        words(ui, &apps);
        if kind == Kind::Microphone {
            let label = if state.muted {
                "Turn the microphone on"
            } else {
                "Mute the microphone"
            };
            if button(ui, label, true).clicked() {
                *pressed = Some(Press::Mute(!state.muted));
            }
        }
        ui.add_space(12.);
    }
    if !any {
        words(ui, "Nothing is in use.");
    }
}
