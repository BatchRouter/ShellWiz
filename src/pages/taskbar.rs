//! Start button, search and pinned apps.
use super::Shown;
use crate::{
    art,
    desktop::{choice_frame, colors, switch_row},
    model::{Appearance, Launcher, SearchStyle, StartMark},
    sketch::{self, Part},
    surfaces::wheel::MiddleClick,
};
use eframe::egui::{self, Align2, Rect, RichText, Sense, Ui, Vec2, pos2, vec2};
use wiz_ui::{
    fonts::{LABEL, font},
    pictures,
    settings::settings_card,
};

pub const PAGE: super::Page = super::Page {
    id: "taskbar",
    title: "Taskbar",
    words: "start button launcher spotlight alignment left center tiles spark icon wiz pinned apps search box hidden middle click scroll wheel windows close",
    rows: &[
        "Open apps from",
        "Start button",
        "Alignment",
        "Taskbar search",
        "Show pinned apps",
        "Middle click",
        "Scroll on an app",
    ],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    let m = &mut *shown.model;
    let look = &mut m.appearance;
    settings_card(ui, "Open apps from", None, |ui| {
        let now = *look;
        let shown = |launcher| Appearance {
            launcher,
            start_button: launcher == Launcher::Start,
            ..now
        };
        let choices = [
            (Launcher::Start, "Start at the taskbar"),
            (Launcher::Middle, "Launcher in the middle"),
        ];
        let answer = pictures(ui, "Open apps from", &mut look.launcher, &choices, {
            |painter, place, &launcher| sketch::paint(painter, place, &shown(launcher), Part::Apps)
        });
        if answer.changed() {
            // The launcher is opened with a key, so it needs no button.
            look.start_button = look.launcher == Launcher::Start;
        }
        crate::mark::show(ui, "", "Open apps from", answer.rect);
        let hint = RichText::new(opened_with(&m.hotkey));
        ui.label(hint.color(colors().muted));
    });
    let look = &mut m.appearance;
    settings_card(ui, "Start button", None, |ui| {
        let top = ui.next_widget_position();
        sketch::switch_row(ui, "Show the Start button", look, Part::Start, |look| {
            &mut look.start_button
        });
        ui.add_enabled_ui(look.start_button, |ui| start_marks(ui, look));
        let place = Rect::from_min_max(top, pos2(ui.max_rect().right(), ui.min_rect().bottom()));
        crate::mark::show(ui, "", "Start button", place);
    });
    settings_card(ui, "Alignment", None, |ui| {
        let now = *look;
        let sides = [(false, "Center"), (true, "Left")];
        let answer = pictures(ui, "Alignment", &mut look.left, &sides, {
            |painter, place, &left| {
                sketch::paint(painter, place, &Appearance { left, ..now }, Part::Row);
            }
        });
        crate::mark::show(ui, "", "Alignment", answer.rect);
    });
    settings_card(ui, "Taskbar search", None, |ui| {
        let now = *look;
        let styles = [
            (SearchStyle::Box, "Box"),
            (SearchStyle::Icon, "Icon"),
            (SearchStyle::Hidden, "Hidden"),
        ];
        let answer = pictures(ui, "Taskbar search", &mut look.search, &styles, {
            |painter, place, &search| {
                sketch::paint(painter, place, &Appearance { search, ..now }, Part::Search);
            }
        });
        crate::mark::show(ui, "", "Taskbar search", answer.rect);
    });
    settings_card(ui, "Pinned apps", None, |ui| {
        sketch::switch_row(ui, "Show pinned apps", look, Part::Pins, |look| {
            &mut look.show_pins
        });
    });
    settings_card(ui, "Apps on the taskbar", None, |ui| {
        let choices = ui.horizontal_wrapped(|ui| {
            ui.label("Middle click");
            for (choice, name) in [
                (MiddleClick::Open, "Open a new window"),
                (MiddleClick::Close, "Close the window"),
                (MiddleClick::Nothing, "Nothing"),
            ] {
                wiz_ui::radio_value(ui, &mut m.appearance.middle_click, choice, name);
            }
        });
        crate::mark::show(ui, "", "Middle click", choices.response.rect);
        let heading = ui.label("Scroll on an app").rect;
        crate::mark::show(ui, "", "Scroll on an app", heading);
        switch_row(ui, "Changes its windows", &mut m.appearance.scroll_windows);
    });
}

fn opened_with(hotkey: &str) -> String {
    if hotkey.is_empty() {
        "The Win key opens it.".to_owned()
    } else {
        format!("The Win key opens it, and so does {hotkey}.")
    }
}

/// The pictures that the Start button can have.
fn start_marks(ui: &mut Ui, look: &mut Appearance) {
    ui.horizontal_wrapped(|ui| {
        for (mark, label) in [
            (StartMark::Tiles, "Tiles"),
            (StartMark::Spark, "Spark"),
            (StartMark::Wiz, "Wiz"),
        ] {
            let selected = look.start_mark == mark;
            let (area, res) = ui.allocate_exact_size(vec2(90., 32.), Sense::click());
            res.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, label)
            });
            choice_frame(ui, area, &res, selected);
            art::start_mark(
                ui.painter(),
                Rect::from_center_size(area.left_center() + vec2(18., 0.), Vec2::splat(18.)),
                mark,
            );
            ui.painter().text(
                area.left_center() + vec2(34., 0.),
                Align2::LEFT_CENTER,
                label,
                font(ui.ctx(), 13., LABEL),
                colors().text,
            );
            if res.clicked() {
                look.start_mark = mark;
            }
        }
    });
}
