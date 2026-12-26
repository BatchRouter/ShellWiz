//! What was decided about search results, each with a way back.
use crate::{
    learned::rules::{self, Change},
    mark,
};
use eframe::egui::{Id, Rect, RichText, Ui, pos2};
use wiz_ui::{Button, Icon, palette, settings::settings_card};

/// Start may have changed the file since it was last read.
const AGAIN: f64 = 2.0;

fn read_again(ui: &Ui) {
    let id = Id::new("search rules read");
    let now = ui.input(|input| input.time);
    let last: Option<f64> = ui.data(|data| data.get_temp(id));
    if last.is_some_and(|last| now - last < AGAIN) {
        return;
    }
    ui.data_mut(|data| data.insert_temp(id, now));
    let ctx = ui.ctx().clone();
    std::thread::spawn(move || {
        let before = rules::shown();
        if rules::read() != before {
            ctx.request_repaint();
        }
    });
}

fn change(ui: &Ui, change: Change) {
    let ctx = ui.ctx().clone();
    rules::apply(change, move |saved| {
        ctx.data_mut(|data| data.insert_temp(failed(), saved.err()));
        ctx.request_repaint();
    });
    ui.ctx().request_repaint();
}

fn failed() -> Id {
    Id::new("search rule not saved")
}

/// The names with a button each, or a sentence when there are none.
fn list(ui: &mut Ui, title: &'static str, none: &str, button: &str, rows: Vec<(String, Change)>) {
    let top = ui.next_widget_position();
    settings_card(ui, title, None, |ui| {
        if rows.is_empty() {
            let muted = palette(ui.ctx()).muted;
            ui.label(RichText::new(none).color(muted));
        }
        if let Some(Some(error)) = ui.data(|data| data.get_temp::<Option<String>>(failed())) {
            let warn = ui.visuals().warn_fg_color;
            ui.label(RichText::new(error).color(warn));
        }
        for (number, (name, undo)) in rows.into_iter().enumerate() {
            ui.push_id(number, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(name);
                    if ui.add(Button::secondary(Icon::Close, button)).clicked() {
                        change(ui, undo);
                    }
                });
            });
        }
    });
    let place = Rect::from_min_max(top, pos2(ui.max_rect().right(), ui.min_rect().bottom()));
    mark::show(ui, "", title, place);
}

pub(in crate::pages) fn cards(ui: &mut Ui) {
    read_again(ui);
    let known = rules::shown();
    let folders = known.left_out.iter().map(|folder| {
        let undo = Change::LookAgain(folder.clone());
        (folder.display().to_string(), undo)
    });
    list(
        ui,
        "Left-out folders",
        "None. A right click on a file result can leave its folder out.",
        "Search it again",
        folders.collect(),
    );
    let kept = known.kept.iter().map(|kept| {
        let undo = Change::Unkeep(kept.key.clone());
        (kept.name.clone(), undo)
    });
    list(
        ui,
        "Kept at the top",
        "None. A right click on a result can keep it at the top.",
        "Stop keeping",
        kept.collect(),
    );
    // Only after somebody said "Not now" in Start.
    if known.no_offer {
        let offer = (
            "You chose not to be asked again.".into(),
            Change::OfferAgain,
        );
        list(ui, "Faster file search", "", "Ask me again", vec![offer]);
    }
}
