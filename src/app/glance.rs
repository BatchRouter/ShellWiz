//! A small bar in the middle of the screen for what a key just changed, such as
//! the volume. It never takes the keyboard or a click.
use super::*;
use crate::{pages::monitors::Light, wm};
use eframe::egui::{Align2, Color32, Painter, Pos2, Stroke, Vec2};
use std::{
    f32::consts::TAU,
    sync::{Mutex, MutexGuard, PoisonError},
};
use wiz_ui::{
    fonts,
    icons::{self, Icon},
};

const TITLE: &str = "Changed";
const SIZE: Vec2 = vec2(280., 52.);
/// How far it stays from the lower edge.
const ABOVE: f32 = 28.;
const STAYS: Duration = Duration::from_millis(1500);
const LEAVES: Duration = Duration::from_millis(160);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sign {
    Speaker,
    Microphone,
    Sun,
    Keys,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Says {
    /// Percent.
    Level(u8),
    Text(String),
}

/// What there is to see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glance {
    sign: Sign,
    off: bool,
    says: Says,
}

impl Glance {
    pub fn volume(percent: u8, muted: bool) -> Self {
        Self {
            sign: Sign::Speaker,
            off: muted,
            says: Says::Level(percent),
        }
    }

    pub fn microphone(muted: bool) -> Self {
        let state = if muted { "off" } else { "on" };
        Self {
            sign: Sign::Microphone,
            off: muted,
            says: Says::Text(format!("Microphone {state}")),
        }
    }

    pub fn light(light: Light, percent: u8) -> Self {
        Self {
            sign: match light {
                Light::Screen => Sign::Sun,
                Light::Keyboard => Sign::Keys,
            },
            off: percent == 0,
            says: Says::Level(percent),
        }
    }

    /// The words of it for a screen reader.
    fn spoken(&self) -> String {
        let percent = match &self.says {
            Says::Text(text) => return text.clone(),
            Says::Level(percent) => percent,
        };
        let what = match self.sign {
            Sign::Speaker => "Volume",
            Sign::Microphone => "Microphone",
            Sign::Sun => "Screen brightness",
            Sign::Keys => "Keyboard light",
        };
        let off = if self.off { ", off" } else { "" };
        format!("{what} {percent}%{off}")
    }

    /// A lock such as Caps Lock, or another keyboard layout.
    pub fn keys(text: String) -> Self {
        Self {
            sign: Sign::Keys,
            off: false,
            says: Says::Text(text),
        }
    }
}

static SHOWN: Mutex<Option<(Glance, Instant)>> = Mutex::new(None);

fn shown() -> MutexGuard<'static, Option<(Glance, Instant)>> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shows this now, instead of what was there.
pub fn show(glance: Glance) {
    *shown() = Some((glance, Instant::now()));
    native::wake();
}

/// Where the display with the window in use ends, or the first display.
fn area() -> [i32; 4] {
    let windows = wm::get();
    let free = windows.free_around(windows.active());
    free.unwrap_or_else(|| windows.work_area())
}

impl App {
    pub(super) fn show_glance(&mut self, ctx: &egui::Context) {
        let now = shown().clone();
        let Some((glance, since)) = now.filter(|_| self.model.appearance.key_bar) else {
            self.glance_at = None;
            return;
        };
        let age = since.elapsed();
        if age >= STAYS + LEAVES {
            *shown() = None;
            self.glance_at = None;
            return;
        }
        let going = age.saturating_sub(STAYS).as_secs_f32() / LEAVES.as_secs_f32();
        ctx.request_repaint_after(if going > 0. {
            Duration::from_millis(16)
        } else {
            STAYS.saturating_sub(age)
        });
        let scale = ctx.pixels_per_point();
        let [left, _, right, bottom] = area().map(|side| side as f32 / scale);
        let corner = pos2((left + right - SIZE.x) / 2., bottom - ABOVE - SIZE.y);
        let place = Rect::from_min_size(corner.round(), SIZE);
        if self.glance_at.replace(place) != Some(place) {
            native::dress_glance(TITLE, place * scale);
        }
        let builder = egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_taskbar(false)
            .with_always_on_top()
            .with_active(false)
            .with_mouse_passthrough(true)
            .with_override_redirect(true)
            .with_position(place.min)
            .with_inner_size(place.size());
        let id = egui::ViewportId::from_hash_of(TITLE);
        let fades = crate::motion::on(ctx);
        ctx.show_viewport_immediate(id, builder, |ui, _| {
            crate::access::window(ui.ctx(), "Changed");
            crate::access::say(ui.ctx(), "glance", &glance.spoken());
            let area = ui.max_rect();
            ui.set_opacity(if fades { 1. - going } else { 1. });
            crate::depth::elsewhere((place * scale).min, || {
                draw(&region(ui, area, "glance"), area, &glance);
            });
        });
    }
}

fn draw(ui: &Ui, area: Rect, glance: &Glance) {
    let colors = wiz_ui::palette(ui.ctx());
    let painter = ui.painter();
    let card = area.shrink(1.);
    crate::depth::panel(painter, card, 14., colors.panel, colors.line);
    let color = if glance.off {
        colors.muted
    } else {
        colors.text
    };
    let sign = pos2(card.left() + 28., card.center().y);
    draw_sign(painter, sign, glance, color);
    let font = fonts::font(ui.ctx(), 14., fonts::LABEL);
    let left = card.left() + 54.;
    match &glance.says {
        Says::Text(text) => {
            let mut job = egui::text::LayoutJob::simple_singleline(text.clone(), font, colors.text);
            job.wrap = egui::text::TextWrapping::truncate_at_width(card.right() - 16. - left);
            let text = painter.layout_job(job);
            let at = pos2(left, card.center().y - text.size().y / 2.);
            painter.galley(at, text, colors.text);
        }
        Says::Level(percent) => {
            let right = card.right() - 58.;
            let line = |to: f32| {
                let from = pos2(left, card.center().y - 3.);
                Rect::from_min_max(from, pos2(to, card.center().y + 3.))
            };
            painter.rect_filled(line(right), 3., colors.line);
            let part = f32::from(*percent).min(100.) / 100.;
            if part > 0. {
                let fill = if glance.off {
                    colors.muted
                } else {
                    colors.accent
                };
                painter.rect_filled(line(left + (right - left) * part), 3., fill);
            }
            let at = pos2(card.right() - 16., card.center().y);
            let number = format!("{percent} %");
            painter.text(at, Align2::RIGHT_CENTER, number, font, color);
        }
    }
}

fn draw_sign(painter: &Painter, center: Pos2, glance: &Glance, color: Color32) {
    let line = Stroke::new(1.6_f32, color);
    match glance.sign {
        Sign::Speaker => {
            let level = match glance.says {
                Says::Level(level) if !glance.off => level,
                _ => 0,
            };
            crate::tray::speaker(painter, center, 22., level, glance.off);
        }
        Sign::Keys => {
            let area = Rect::from_center_size(center, Vec2::splat(20.));
            icons::paint(painter, area, Icon::Keyboard, color, color);
        }
        Sign::Sun => {
            painter.circle_stroke(center, 4., line);
            for ray in 0..8 {
                let way = Vec2::angled(TAU * ray as f32 / 8.);
                painter.line_segment([center + way * 6.8, center + way * 9.], line);
            }
        }
        Sign::Microphone => {
            let head = Rect::from_center_size(center - vec2(0., 2.5), vec2(6., 11.));
            painter.rect_stroke(head, 3., line, egui::StrokeKind::Middle);
            let bow = (0..=12).map(|step| {
                let way = Vec2::angled(TAU / 2. * step as f32 / 12.);
                center + vec2(way.x * 6.5, way.y * 6.5 - 1.)
            });
            painter.line(bow.collect(), line);
            painter.line_segment([center + vec2(0., 5.5), center + vec2(0., 9.)], line);
            if glance.off {
                let across = vec2(7.5, 8.);
                painter.line_segment([center - across, center + across], line);
            }
        }
    }
}
