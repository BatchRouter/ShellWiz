//! The card for the corners of the screen: a small drawing with what each
//! corner does beside it.
use crate::{
    center,
    desktop::switch_row,
    model::{Appearance, CornerWait},
    pages::command_list,
    sketch::{self, Part},
};
use eframe::egui::{Align, Layout, Sense, Stroke, StrokeKind, Ui, vec2};
use wiz_ui::{CONTROL_HEIGHT, Dropdown};

const NAMES: [&str; 4] = ["Top left", "Top right", "Bottom left", "Bottom right"];
const PICTURE: [f32; 2] = [200., 120.];
const GAP: f32 = 14.;
/// Lists get narrower, and below that they go under the drawing.
const LIST: [f32; 2] = [130., 220.];

pub fn show(ui: &mut Ui, look: &mut Appearance) {
    center::muted(ui, "Move the pointer into a corner to start something.");
    let room = (ui.available_width() - PICTURE[0] - 2. * GAP) / 2.;
    let width = room.min(LIST[1]);
    if width >= LIST[0] {
        ui.horizontal_top(|ui| {
            let rest = ui.available_width() - PICTURE[0] - 2. * width;
            ui.spacing_mut().item_spacing.x = rest / 2.;
            side(ui, look, [0, 2], width);
            picture(ui, look);
            side(ui, look, [1, 3], width);
        });
    } else {
        picture(ui, look);
        for (corner, name) in NAMES.into_iter().enumerate() {
            center::row(ui, name, "", |ui| {
                list(ui, look, corner, LIST[1]);
            });
        }
    }
    center::row(
        ui,
        "Rest in the corner",
        "Before it starts something.",
        |ui| {
            let waits = [
                (CornerWait::None, "Not at all"),
                (CornerWait::Short, "A moment"),
                (CornerWait::Long, "Longer"),
            ];
            let list = Dropdown::new("Rest in the corner", &mut look.corner_wait, &waits);
            ui.add(list.width(LIST[1]));
        },
    );
    let full = "Also while an app fills the screen";
    switch_row(ui, full, &mut look.corners_full_screen);
}

/// The two corners at one side, at the height where they are.
fn side(ui: &mut Ui, look: &mut Appearance, corners: [usize; 2], width: f32) {
    let layout = Layout::top_down(Align::Min);
    ui.allocate_ui_with_layout(vec2(width, PICTURE[1]), layout, |ui| {
        ui.spacing_mut().item_spacing.y = 4.;
        let words = ui.spacing().interact_size.y.max(18.);
        for (row, corner) in corners.into_iter().enumerate() {
            if row > 0 {
                let used = 2. * (words + CONTROL_HEIGHT + 4.);
                ui.add_space((PICTURE[1] - used - 8.).max(0.));
            }
            ui.allocate_ui_with_layout(
                vec2(width, words),
                Layout::left_to_right(Align::Center),
                |ui| center::muted(ui, NAMES[corner]),
            );
            list(ui, look, corner, width);
        }
    });
}

fn list(ui: &mut Ui, look: &mut Appearance, corner: usize, width: f32) {
    let starts = match corner {
        0 => &mut look.corner_top_left,
        1 => &mut look.corner_top_right,
        2 => &mut look.corner_bottom_left,
        _ => &mut look.corner_bottom_right,
    };
    ui.push_id(corner, |ui| {
        command_list::show(ui, NAMES[corner], starts, width)
    });
}

fn picture(ui: &mut Ui, look: &Appearance) {
    let (place, _) = ui.allocate_exact_size(PICTURE.into(), Sense::hover());
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(place));
    sketch::paint(&painter, place, look, Part::Corners);
    let line = Stroke::new(1_f32, wiz_ui::palette(ui.ctx()).line);
    ui.painter()
        .rect_stroke(place, 4., line, StrokeKind::Outside);
}
