//! How windows and workspaces behave.
use super::Shown;
use crate::{
    center,
    desktop::switch_row,
    model::{Appearance, NewWindows},
};
use eframe::egui::{ComboBox, Ui};
use wiz_ui::{Slider, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "multitasking",
    title: "Windows & workspaces",
    words: "title bar buttons snap assist tiling focus alt tab switcher corners hot effects animations placement",
    rows: &[
        "Offer the other windows for the free side",
        SNAP,
        STICK,
        OPEN,
    ],
    show,
};

const SNAP: &str = "Snap windows at the screen edges";
const STICK: &str = "Windows stick to each other";
const OPEN: &str = "New windows open";

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    settings_card(ui, "A window on one side of the screen", None, |ui| {
        let assist = &mut shown.model.appearance.snap_assist;
        switch_row(ui, "Offer the other windows for the free side", assist);
    });
    if crate::session::own() && crate::wm::ours::get().is_some() {
        settings_card(ui, "Snapping and new windows", None, |ui| {
            placing(ui, &mut shown.model.appearance);
        });
    }
    shown.options_page(ui, "This desktop does not have more of these settings.");
}

/// Other desktops keep these themselves.
fn placing(ui: &mut Ui, look: &mut Appearance) {
    switch_row(ui, SNAP, &mut look.snap_edges);
    center::row(ui, STICK, "Hold Ctrl for one move without it.", |ui| {
        let mut within = f64::from(look.stick_within);
        let slider = Slider::new(&mut within, 0.0..=40.0).step(5.0);
        ui.add(slider.width(144.).unit(" px"));
        look.stick_within = within as u8;
    });
    let name = |choice| match choice {
        NewWindows::Middle => "In the middle",
        NewWindows::Room => "Where there is room",
        NewWindows::Pointer => "At the pointer",
    };
    center::row(ui, OPEN, "", |ui| {
        let own = &mut look.new_windows;
        ComboBox::from_id_salt(OPEN)
            .selected_text(name(*own))
            .show_ui(ui, |ui| {
                for choice in [NewWindows::Middle, NewWindows::Room, NewWindows::Pointer] {
                    ui.selectable_value(own, choice, name(choice));
                }
            });
    });
}
