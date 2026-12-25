//! Start button, search and pinned apps.
use super::Shown;
use crate::{
    art,
    desktop::{choice_frame, colors, switch_row},
    model::{SearchStyle, StartMark},
};
use eframe::egui::{self, Align2, Rect, Sense, Ui, Vec2, vec2};
use wiz_ui::{
    fonts::{LABEL, font},
    settings::settings_card,
};

pub const PAGE: super::Page = super::Page {
    id: "taskbar",
    title: "Taskbar",
    words: "start alignment left center tiles spark icon wiz pinned apps search box hidden",
    rows: &["Show pinned apps"],
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    let m = &mut *shown.model;
    settings_card(ui, "Start button", None, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (mark, label) in [
                (StartMark::Tiles, "Tiles"),
                (StartMark::Spark, "Spark"),
                (StartMark::Wiz, "Wiz"),
            ] {
                let selected = m.appearance.start_mark == mark;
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
                    m.appearance.start_mark = mark;
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("Alignment");
            wiz_ui::radio_value(ui, &mut m.appearance.left, true, "Left");
            wiz_ui::radio_value(ui, &mut m.appearance.left, false, "Center");
        });
    });
    settings_card(ui, "Taskbar search", None, |ui| {
        ui.horizontal_wrapped(|ui| {
            for (style, name) in [
                (SearchStyle::Box, "Box"),
                (SearchStyle::Icon, "Icon"),
                (SearchStyle::Hidden, "Hidden"),
            ] {
                wiz_ui::radio_value(ui, &mut m.appearance.search, style, name);
            }
        });
        switch_row(ui, "Show pinned apps", &mut m.appearance.show_pins);
    });
}
