//! The notification history, grouped by app.
use super::super::{
    Line,
    server::{self, Inbox, Note, Signal},
};
use super::{Card, Hit, act, card, load, small};
use eframe::egui::{self, RichText, Ui, UiBuilder};
use std::collections::VecDeque;
use wiz_ui::fonts;

/// ShellWiz's own messages form a group of their own.
const OWN_NAME: &str = "Desktop";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Item {
    /// Found by its order.
    Own(u64),
    /// Found by its id.
    App(u32),
}

#[derive(Debug)]
struct Group {
    /// Whether these are our own messages, and the app's name.
    key: (bool, String),
    /// Newest first.
    items: Vec<Item>,
}

/// The app with the newest entry comes first.
fn groups(own: &VecDeque<Line>, notes: &[Note]) -> Vec<Group> {
    let mine = own
        .iter()
        .map(|line| (line.order, (true, OWN_NAME), Item::Own(line.order)));
    let theirs = notes.iter().map(|note| {
        let name = if note.app.is_empty() {
            "App"
        } else {
            &note.app
        };
        (note.order, (false, name), Item::App(note.id))
    });
    let mut all: Vec<_> = mine.chain(theirs).collect();
    all.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    let mut groups: Vec<Group> = Vec::new();
    for (_, (ours, name), item) in all {
        match groups
            .iter_mut()
            .find(|group| group.key.0 == ours && group.key.1 == name)
        {
            Some(group) => group.items.push(item),
            None => groups.push(Group {
                key: (ours, name.to_owned()),
                items: vec![item],
            }),
        }
    }
    groups
}

fn clear_group(inbox: &mut Inbox, own: &mut VecDeque<Line>, group: &Group) -> Vec<Signal> {
    let mut ids = Vec::new();
    for &item in &group.items {
        match item {
            Item::Own(order) => own.retain(|line| line.order != order),
            Item::App(id) => ids.push(id),
        }
    }
    inbox.open.remove(&group.key);
    inbox.dismiss(&ids)
}

/// The history panel: app notifications and ShellWiz's own messages.
pub fn panel(ui: &mut Ui, own: &mut VecDeque<Line>) {
    let mut inbox = server::inbox();
    let signals = show(ui, &mut inbox, own, server::serving());
    server::send(signals);
}

/// Draws the panel and returns what apps have to be told.
fn show(ui: &mut Ui, inbox: &mut Inbox, own: &mut VecDeque<Line>, serving: bool) -> Vec<Signal> {
    let p = wiz_ui::palette(ui.ctx());
    super::super::gui_background(ui);
    inbox.panel_pass = Some(ui.ctx().cumulative_pass_nr());
    let mut signals = Vec::new();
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
                    signals.extend(inbox.clear());
                }
            });
        });
        ui.add_space(4.);
        if serving {
            quiet_switch(ui, inbox);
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
                for group in groups(own, &inbox.notes) {
                    ui.push_id(&group.key, |ui| {
                        signals.extend(show_group(ui, inbox, own, &group, width));
                    });
                    ui.add_space(8.);
                }
            });
    });
    signals
}

fn quiet_switch(ui: &mut Ui, inbox: &mut Inbox) {
    let size = egui::vec2(ui.available_width(), wiz_ui::CONTROL_HEIGHT);
    let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let mut on = inbox.quiet.on;
    wiz_ui::switch_at(ui, area, &mut on, "Quiet mode");
    if on != inbox.quiet.on {
        inbox.quiet.on = on;
        server::save(inbox.quiet.clone());
    }
    if let Some(problem) = server::problem() {
        ui.colored_label(ui.visuals().warn_fg_color, problem);
    }
}

/// The app once, its newest notification, and the others behind a button.
fn show_group(
    ui: &mut Ui,
    inbox: &mut Inbox,
    own: &mut VecDeque<Line>,
    group: &Group,
    width: f32,
) -> Vec<Signal> {
    let p = wiz_ui::palette(ui.ctx());
    let ctx = ui.ctx().clone();
    let mut signals = Vec::new();
    let icon = group.items.iter().find_map(|&item| {
        let Item::App(id) = item else { return None };
        let note = inbox.notes.iter_mut().find(|n| n.id == id)?;
        load(&ctx, &mut note.icon_texture, &note.icon);
        note.icon_texture.clone()
    });
    let mut cleared = false;
    ui.horizontal(|ui| {
        ui.set_width(width);
        if let Some(icon) = &icon {
            small(ui, icon);
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            cleared = ui
                .button("Clear")
                .on_hover_text("Clear all from this app")
                .clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let name = RichText::new(&group.key.1).color(p.text).strong();
                ui.add(egui::Label::new(name).truncate());
            });
        });
    });
    if cleared {
        return clear_group(inbox, own, group);
    }
    let open = inbox.open.contains(&group.key);
    for (at, &item) in group.items.iter().enumerate() {
        match item {
            Item::Own(order) if at == 0 || open => {
                let Some(line) = own.iter().find(|line| line.order == order) else {
                    continue;
                };
                let mut message = Card {
                    app: "",
                    time: &line.time,
                    title: "",
                    body: &line.message,
                    picture: None,
                    actions: &[],
                    reply: None,
                    clickable: false,
                    swipe: false,
                    critical: false,
                    rows: 8,
                };
                let hit = ui
                    .push_id(order, |ui| message.show(ui, width, p.surface).0)
                    .inner;
                if let Some(Hit::Dismiss) = hit {
                    own.retain(|line| line.order != order);
                }
            }
            Item::App(id) => {
                let Some(note) = inbox.notes.iter_mut().find(|n| n.id == id) else {
                    continue;
                };
                // A half written reply stays where it was.
                if at > 0 && !open && note.draft.is_empty() {
                    continue;
                }
                let mut view = card(note, &ctx, true);
                let hit = ui.push_id(id, |ui| view.show(ui, width, p.surface).0).inner;
                if let Some(hit) = hit {
                    signals.extend(act(inbox, id, hit));
                }
            }
            Item::Own(_) => continue,
        }
        ui.add_space(4.);
    }
    let more = group.items.len() - 1;
    if more > 0 {
        let label = if open {
            "Show less".to_owned()
        } else {
            format!("{more} more")
        };
        if ui.button(label).clicked() && !inbox.open.remove(&group.key) {
            inbox.open.insert(group.key.clone());
        }
    }
    signals
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
