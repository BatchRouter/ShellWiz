//! One notification as a card, and the pop-ups.
use super::server::{self, DISMISSED, Inbox, MAX_REPLY, Note};
use eframe::egui::{
    self, Align2, Id, Order, Pos2, Rect, RichText, Sense, Ui, UiBuilder, pos2, vec2,
};
use std::{sync::Arc, time::Instant};
use wiz_ui::fonts;

#[path = "banners/list.rs"]
mod list;
pub(super) use list::panel;

const BANNER_WIDTH: f32 = 340.;

enum Hit {
    Dismiss,
    Open,
    Action(String),
    Reply,
}

struct Reply<'a> {
    id: u32,
    hint: &'a str,
    draft: &'a mut String,
}

struct Card<'a> {
    /// Empty where a group already names the app.
    app: &'a str,
    time: &'a str,
    title: &'a str,
    body: &'a str,
    picture: Option<&'a egui::TextureHandle>,
    actions: &'a [(String, String)],
    reply: Option<Reply<'a>>,
    clickable: bool,
    critical: bool,
    rows: usize,
}

fn lines(ui: &mut Ui, text: &str, color: egui::Color32, size: f32, strong: bool, rows: usize) {
    let family = if strong {
        fonts::HEADING
    } else {
        fonts::REGULAR
    };
    let mut job = egui::text::LayoutJob::single_section(
        text.to_owned(),
        egui::TextFormat::simple(fonts::font(ui.ctx(), size, family), color),
    );
    job.wrap.max_rows = rows;
    job.wrap.max_width = ui.available_width();
    let galley = ui.painter().layout_job(job);
    ui.add(egui::Label::new(galley));
}

/// A small picture at the start of a line.
fn small(ui: &mut Ui, picture: &egui::TextureHandle) {
    ui.add(
        egui::Image::new(picture)
            .fit_to_exact_size(vec2(18., 18.))
            .corner_radius(4),
    );
}

impl Card<'_> {
    fn show(&mut self, ui: &mut Ui, width: f32, fill: egui::Color32) -> (Option<Hit>, Rect) {
        let p = wiz_ui::palette(ui.ctx());
        let mut hit = None;
        let sense = if self.clickable {
            Sense::click()
        } else {
            Sense::hover()
        };
        let card = ui.scope_builder(UiBuilder::new().sense(sense), |ui| {
            let hovered = self.clickable && ui.response().hovered();
            egui::Frame::NONE
                .fill(if hovered { p.hover } else { fill })
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    if self.critical { p.accent } else { p.line },
                ))
                .corner_radius(12)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(width - 26.);
                    // Selecting text would take the clicks meant for the card.
                    ui.style_mut().interaction.selectable_labels = false;
                    self.header(ui, &mut hit);
                    if !self.title.is_empty() {
                        lines(ui, self.title, p.text, 14., true, 2);
                    }
                    if !self.body.is_empty() {
                        let color = if self.title.is_empty() {
                            p.text
                        } else {
                            p.muted
                        };
                        lines(ui, self.body, color, 13., false, self.rows);
                    }
                    if !self.actions.is_empty() {
                        ui.add_space(4.);
                        ui.horizontal_wrapped(|ui| {
                            for (key, label) in self.actions {
                                if ui.button(label).clicked() {
                                    hit = Some(Hit::Action(key.clone()));
                                }
                            }
                        });
                    }
                    if let Some(reply) = &mut self.reply {
                        reply.show(ui, &mut hit);
                    }
                });
        });
        if hit.is_none() && self.clickable && card.response.clicked() {
            hit = Some(Hit::Open);
        }
        (hit, card.response.rect)
    }

    fn header(&self, ui: &mut Ui, hit: &mut Option<Hit>) {
        let p = wiz_ui::palette(ui.ctx());
        ui.horizontal(|ui| {
            if let Some(picture) = self.picture {
                small(ui, picture);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("×").on_hover_text("Dismiss").clicked() {
                    *hit = Some(Hit::Dismiss);
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let text = if self.app.is_empty() {
                        self.time.to_owned()
                    } else {
                        format!("{}   {}", self.app, self.time)
                    };
                    let text = RichText::new(text).size(12.).color(p.accent);
                    ui.add(egui::Label::new(text).truncate());
                });
            });
        });
    }
}

impl Reply<'_> {
    fn show(&mut self, ui: &mut Ui, hit: &mut Option<Hit>) {
        ui.add_space(4.);
        ui.horizontal(|ui| {
            let hint = if self.hint.is_empty() {
                "Reply"
            } else {
                self.hint
            };
            let field = ui.add(
                egui::TextEdit::singleline(self.draft)
                    .id(Id::new(("notification-reply", self.id)))
                    .hint_text(hint)
                    .char_limit(MAX_REPLY)
                    .desired_width((ui.available_width() - 70.).max(60.)),
            );
            let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let filled = !self.draft.trim().is_empty();
            let send = ui.add_enabled(filled, egui::Button::new("Send"));
            if filled && (send.clicked() || entered) {
                *hit = Some(Hit::Reply);
            }
        });
    }
}

fn load(
    ctx: &egui::Context,
    texture: &mut Option<egui::TextureHandle>,
    image: &Option<Arc<egui::ColorImage>>,
) {
    if texture.is_none()
        && let Some(image) = image
    {
        *texture =
            Some(ctx.load_texture("notification", image.clone(), egui::TextureOptions::LINEAR));
    }
}

/// A card for a note: in the list under its app, or alone as a pop-up.
fn card<'a>(note: &'a mut Note, ctx: &egui::Context, listed: bool) -> Card<'a> {
    load(ctx, &mut note.texture, &note.picture);
    load(ctx, &mut note.icon_texture, &note.icon);
    let critical = note.critical();
    // Pop-ups never take the keyboard, so replies are written in the list.
    let reply = (listed && !note.gone)
        .then_some(note.reply.as_deref())
        .flatten()
        .map(|hint| Reply {
            id: note.id,
            hint,
            draft: &mut note.draft,
        });
    let actions = if note.gone { &[] } else { &note.actions[..] };
    Card {
        app: if listed { "" } else { &note.app },
        time: &note.time,
        title: &note.title,
        body: &note.body,
        picture: if listed {
            note.texture.as_ref()
        } else {
            note.texture.as_ref().or(note.icon_texture.as_ref())
        },
        actions,
        reply,
        clickable: note.default_action && !note.gone,
        critical,
        rows: if listed { 6 } else { 3 },
    }
}

fn act(inbox: &mut Inbox, id: u32, hit: Hit) -> Vec<server::Signal> {
    match hit {
        Hit::Dismiss => inbox.remove(id, DISMISSED).into_iter().collect(),
        Hit::Open => inbox.invoke(id, "default"),
        Hit::Action(key) => inbox.invoke(id, &key),
        Hit::Reply => inbox.reply(id),
    }
}

/// Draws the current pop-ups in the bottom right of `area`, above the taskbar.
/// Returns the space used, which must be part of the window's clickable region.
pub fn banners(ctx: &egui::Context, area: Rect) -> Option<Rect> {
    let mut inbox = server::inbox();
    let now = Instant::now();
    let passed = inbox
        .ticked
        .replace(now)
        .map_or_else(Default::default, |then| now - then);
    // The open history already shows everything.
    let pass = ctx.cumulative_pass_nr();
    let history = inbox.panel_pass.is_some_and(|at| pass <= at + 1);
    let hovered = inbox.hovered.take();
    let mut over = Vec::new();
    for note in &mut inbox.notes {
        let id = note.id;
        if let Some(banner) = &mut note.banner {
            if let Some(left) = &mut banner.left
                && hovered != Some(id)
            {
                *left = left.saturating_sub(passed);
                if left.is_zero() {
                    over.push(id);
                    continue;
                }
                ctx.request_repaint_after(*left);
            }
            if history {
                over.push(id);
            }
        }
    }
    for id in over {
        server::send(inbox.retire(id));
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
    let corner: Pos2 = pos2(area.right() - 12., area.bottom() - 10.);
    let mut chosen = None;
    let mut under_pointer = None;
    let width = BANNER_WIDTH.min(area.width() - 24.);
    let response = egui::Area::new(Id::new("shellwiz-banners"))
        .order(Order::Foreground)
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(corner)
        .show(ctx, |ui| {
            let p = wiz_ui::palette(ui.ctx());
            ui.set_width(width);
            // The newest sits next to the taskbar.
            for &id in shown.iter().rev() {
                let Some(note) = inbox.notes.iter_mut().find(|n| n.id == id) else {
                    continue;
                };
                let mut view = card(note, ctx, false);
                let (hit, rect) = ui.push_id(id, |ui| view.show(ui, width, p.panel)).inner;
                if ui.rect_contains_pointer(rect) {
                    under_pointer = Some(id);
                }
                if let Some(hit) = hit {
                    chosen = Some((id, hit));
                }
            }
        });
    inbox.hovered = under_pointer;
    if let Some((id, hit)) = chosen
        && !ctx.will_discard()
    {
        server::send(act(&mut inbox, id, hit));
        ctx.request_repaint();
    }
    Some(response.response.rect)
}
