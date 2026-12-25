//! The notification history and pop-ups.
use super::{
    Line,
    server::{self, DISMISSED, Inbox, Note},
};
use eframe::egui::{
    self, Align2, Id, Order, Pos2, Rect, RichText, Sense, Ui, UiBuilder, pos2, vec2,
};
use std::{collections::VecDeque, time::Instant};
use wiz_ui::fonts;

const BANNER_WIDTH: f32 = 340.;

enum Hit {
    Dismiss,
    Open,
    Action(String),
}

struct Card<'a> {
    app: &'a str,
    time: &'a str,
    title: &'a str,
    body: &'a str,
    picture: Option<&'a egui::TextureHandle>,
    actions: &'a [(String, String)],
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

impl Card<'_> {
    fn show(&self, ui: &mut Ui, width: f32, fill: egui::Color32) -> (Option<Hit>, Rect) {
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
                    ui.horizontal(|ui| {
                        if let Some(picture) = self.picture {
                            ui.add(
                                egui::Image::new(picture)
                                    .fit_to_exact_size(vec2(18., 18.))
                                    .corner_radius(4),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("×").on_hover_text("Dismiss").clicked() {
                                hit = Some(Hit::Dismiss);
                            }
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(format!("{}   {}", self.app, self.time))
                                                .size(12.)
                                                .color(p.accent),
                                        )
                                        .truncate(),
                                    );
                                },
                            );
                        });
                    });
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
                });
        });
        if hit.is_none() && self.clickable && card.response.clicked() {
            hit = Some(Hit::Open);
        }
        (hit, card.response.rect)
    }
}

fn card<'a>(note: &'a mut Note, ctx: &egui::Context, rows: usize) -> Card<'a> {
    if note.texture.is_none()
        && let Some(picture) = &note.picture
    {
        note.texture = Some(ctx.load_texture(
            "notification",
            picture.clone(),
            egui::TextureOptions::LINEAR,
        ));
    }
    Card {
        app: &note.app,
        time: &note.time,
        title: &note.title,
        body: &note.body,
        picture: note.texture.as_ref(),
        actions: &note.actions,
        clickable: note.default_action,
        critical: note.critical,
        rows,
    }
}

fn act(inbox: &mut Inbox, id: u32, hit: Hit) {
    match hit {
        Hit::Dismiss => server::send(inbox.remove(id, DISMISSED)),
        Hit::Open => server::send(inbox.invoke(id, "default")),
        Hit::Action(key) => server::send(inbox.invoke(id, &key)),
    }
}

/// The history panel: app notifications and ShellWiz's own messages by age.
pub(super) fn panel(ui: &mut Ui, own: &mut VecDeque<Line>) {
    let p = wiz_ui::palette(ui.ctx());
    super::gui_background(ui);
    let mut inbox = server::inbox();
    inbox.panel_pass = Some(ui.ctx().cumulative_pass_nr());
    let bounds = ui.max_rect().shrink(17.);
    ui.scope_builder(UiBuilder::new().max_rect(bounds), |ui| {
        ui.set_width(bounds.width());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Notifications")
                    .color(p.text)
                    .font(fonts::font(ui.ctx(), 19., fonts::HEADING)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let any = !own.is_empty() || !inbox.notes.is_empty();
                if ui
                    .add_enabled(any, egui::Button::new("Clear all"))
                    .clicked()
                {
                    own.clear();
                    server::send(inbox.clear());
                }
            });
        });
        ui.add_space(4.);
        if server::serving() {
            if ui
                .checkbox(&mut inbox.do_not_disturb, "Do not disturb")
                .changed()
                && let Err(error) = server::remember_quiet(inbox.do_not_disturb)
            {
                eprintln!("ShellWiz: {error}");
            }
        } else {
            ui.label(
                RichText::new("Another program shows app notifications here.")
                    .color(p.muted)
                    .size(12.),
            );
        }
        ui.add_space(8.);
        if own.is_empty() && inbox.notes.is_empty() {
            ui.add_space(80.);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("You're all caught up")
                        .size(17.)
                        .strong()
                        .color(p.text),
                );
                ui.add_space(6.);
                ui.label("New notifications will appear here.");
            });
        }
        egui::ScrollArea::vertical()
            .max_height((bounds.bottom() - ui.cursor().top()).max(40.))
            .show(ui, |ui| {
                let width = bounds.width() - 8.;
                let fill = p.surface;
                let (mut mine, mut theirs) = (0, 0);
                let (mut drop_own, mut chosen) = (None, None);
                loop {
                    let ctx = ui.ctx().clone();
                    let newer_own = own.get(mine).is_some_and(|line| {
                        inbox
                            .notes
                            .get(theirs)
                            .is_none_or(|note| line.order > note.order)
                    });
                    if newer_own {
                        let line = &own[mine];
                        let message = Card {
                            app: "Desktop",
                            time: &line.time,
                            title: "",
                            body: &line.message,
                            picture: None,
                            actions: &[],
                            clickable: false,
                            critical: false,
                            rows: 8,
                        };
                        let hit = ui
                            .push_id(("own", line.order), |ui| message.show(ui, width, fill).0)
                            .inner;
                        if hit.is_some() {
                            drop_own = Some(mine);
                        }
                        mine += 1;
                    } else if let Some(note) = inbox.notes.get_mut(theirs) {
                        let id = note.id;
                        let shown = card(note, &ctx, 6);
                        if let Some(hit) = ui
                            .push_id(("app", id), |ui| shown.show(ui, width, fill).0)
                            .inner
                        {
                            chosen = Some((id, hit));
                        }
                        theirs += 1;
                    } else {
                        break;
                    }
                    ui.add_space(6.);
                }
                if let Some(at) = drop_own {
                    own.remove(at);
                }
                if let Some((id, hit)) = chosen {
                    act(&mut inbox, id, hit);
                }
            });
    });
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
                let view = card(note, ctx, 3);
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
        act(&mut inbox, id, hit);
        ctx.request_repaint();
    }
    Some(response.response.rect)
}
