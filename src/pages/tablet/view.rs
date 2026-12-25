//! The card of one tablet.
use super::{Change, Settings, area};
use crate::center;
use eframe::egui::{ComboBox, CornerRadius, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use wiz_ui::{Slider, settings::settings_card};

const PEN: [(&str, &str); 5] = [
    ("default", "What it usually does"),
    ("middle", "Middle click"),
    ("right", "Right click"),
    ("back", "Back"),
    ("forward", "Forward"),
];

/// Action, keys and name.
const PAD: [(&str, &str, &str); 9] = [
    ("none", "", "Nothing"),
    ("switch-monitor", "", "Move to the next display"),
    ("help", "", "Show what the buttons do"),
    ("keybinding", "<Control>z", "Undo"),
    ("keybinding", "<Control><Shift>z", "Redo"),
    ("keybinding", "<Control>c", "Copy"),
    ("keybinding", "<Control>v", "Paste"),
    ("keybinding", "<Control>plus", "Zoom in"),
    ("keybinding", "<Control>minus", "Zoom out"),
];

/// From the softest to the firmest pen.
pub const CURVES: [&str; 7] = [
    "[0, 75, 25, 100]",
    "[0, 50, 50, 100]",
    "[0, 25, 75, 100]",
    "[0, 0, 100, 100]",
    "[25, 0, 100, 75]",
    "[50, 0, 100, 50]",
    "[75, 0, 100, 25]",
];

/// The tablet seen from above, with the used part filled in.
fn drawing(ui: &mut Ui, edges: [f64; 4]) {
    let (rect, _) = ui.allocate_exact_size(vec2(240., 150.), Sense::hover());
    let colors = wiz_ui::palette(ui.ctx());
    let [left, right, top, bottom] = edges.map(|edge| edge as f32);
    let (width, height) = (rect.width(), rect.height());
    let used = eframe::egui::Rect::from_min_max(
        rect.min + vec2(left * width, top * height),
        pos2(
            rect.right() - right * width,
            rect.bottom() - bottom * height,
        ),
    );
    ui.painter()
        .rect_filled(used, CornerRadius::same(4), colors.accent);
    let line = Stroke::new(1.0_f32, colors.muted);
    ui.painter()
        .rect_stroke(rect, CornerRadius::same(8), line, StrokeKind::Inside);
}

fn areas(ui: &mut Ui, settings: &mut Settings) -> Option<Change> {
    let mut save = false;
    drawing(ui, settings.area);
    for (index, name) in ["Left", "Right", "Top", "Bottom"].into_iter().enumerate() {
        let mut percent = settings.area[index] * 100.;
        center::row(
            ui,
            &format!("Not used at the {}", name.to_lowercase()),
            "",
            |ui| {
                let most = (1. - area::LEAST - settings.area[index ^ 1]) * 100.;
                let slider = Slider::new(&mut percent, 0.0..=most.max(0.))
                    .step(1.)
                    .width(180.)
                    .unit(" %");
                let response = ui.add(slider);
                if response.changed() {
                    settings.area[index] = percent / 100.;
                }
                save |= response.drag_stopped() || (response.changed() && !response.dragged());
            },
        );
    }
    save.then_some(Change::Area(settings.area))
}

fn pen(ui: &mut Ui, settings: &mut Settings, change: &mut Option<Change>) {
    for (index, name) in ["Lower pen button", "Upper pen button"]
        .into_iter()
        .enumerate()
    {
        let current = &mut settings.pen[index];
        if current.is_empty() {
            continue;
        }
        center::row(ui, name, "", |ui| {
            let shown = PEN.iter().find(|(value, _)| value == current);
            ComboBox::from_id_salt(name)
                .selected_text(shown.map_or("Something else", |(_, name)| name))
                .width(220.)
                .show_ui(ui, |ui| {
                    for (value, label) in PEN {
                        if ui.selectable_label(current == value, label).clicked() {
                            *current = value.into();
                            *change = Some(Change::Pen(index, value));
                        }
                    }
                });
        });
    }
    if !settings.pressure.is_empty() {
        let found = CURVES.iter().position(|curve| *curve == settings.pressure);
        let mut step = found.unwrap_or(3);
        center::row(ui, "Pen pressure", "Soft to firm", |ui| {
            let response = ui.add(Slider::new(&mut step, 0..=CURVES.len() - 1).width(180.));
            if response.changed() {
                settings.pressure = CURVES[step].into();
            }
            let dragged = response.drag_stopped();
            if dragged || (response.changed() && !response.dragged()) {
                *change = Some(Change::Pressure(step));
            }
        });
    }
}

fn pads(ui: &mut Ui, settings: &mut Settings, change: &mut Option<Change>) {
    for (index, (action, keys)) in settings.pads.iter_mut().enumerate() {
        let name = format!("Tablet button {}", index + 1);
        center::row(ui, &name, "", |ui| {
            let shown = PAD
                .iter()
                .find(|(a, k, _)| a == action && (*a != "keybinding" || k == keys));
            ComboBox::from_id_salt(&name)
                .selected_text(shown.map_or("Other keys", |(_, _, name)| name))
                .width(220.)
                .show_ui(ui, |ui| {
                    for (value, typed, label) in PAD {
                        let on = shown.is_some_and(|found| found.2 == label);
                        if ui.selectable_label(on, label).clicked() {
                            (*action, *keys) = (value.into(), typed.into());
                            *change = Some(Change::Pad(index, value, typed));
                        }
                    }
                });
        });
    }
}

pub fn show(
    ui: &mut Ui,
    settings: &mut Settings,
    screens: &[(String, [String; 3])],
) -> Option<Change> {
    let mut change = None;
    let name = settings.tablet.name.clone();
    settings_card(ui, &name, None, |ui| {
        center::row(ui, "Draws on", "", |ui| {
            let shown = screens.iter().find(|(_, id)| *id == settings.output);
            ComboBox::from_id_salt("output")
                .selected_text(shown.map_or("All displays", |(name, _)| name))
                .width(220.)
                .show_ui(ui, |ui| {
                    let all = ("All displays".to_owned(), Default::default());
                    for (name, id) in std::iter::once(&all).chain(screens) {
                        if ui.selectable_label(*id == settings.output, name).clicked() {
                            settings.output = id.clone();
                            change = Some(Change::Output(id.clone()));
                        }
                    }
                });
        });
        center::row(ui, "Left-handed", "The tablet is turned around", |ui| {
            let before = settings.left_handed;
            center::switch(ui, &mut settings.left_handed, "Left-handed");
            if before != settings.left_handed {
                change = Some(Change::LeftHanded(settings.left_handed));
            }
        });
        center::row(
            ui,
            "Keep the shape",
            "Circles stay round on the display",
            |ui| {
                let before = settings.keep_shape;
                center::switch(ui, &mut settings.keep_shape, "Keep the shape");
                if before != settings.keep_shape {
                    change = Some(Change::KeepShape(settings.keep_shape));
                }
            },
        );
        pen(ui, settings, &mut change);
        pads(ui, settings, &mut change);
        ui.separator();
        if let Some(area) = areas(ui, settings) {
            change = Some(area);
        }
    });
    change
}
