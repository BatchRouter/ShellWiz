//! Fingers on a touchpad or touchscreen.
#[cfg(target_os = "linux")]
use super::command_list;
#[cfg(target_os = "linux")]
use crate::{center, desktop::switch_row, model::Appearance};
#[cfg(target_os = "linux")]
use eframe::egui::Ui;
#[cfg(target_os = "linux")]
use wiz_ui::settings::settings_card;

pub const PAGE: super::Page = super::Page {
    id: "gestures",
    title: "Gestures",
    words: "touchpad touchscreen fingers swipe pinch tap",
    rows: &[],
    show: |ui, shown| {
        #[cfg(target_os = "linux")]
        if crate::session::own() && crate::wm::ours::get().is_some() {
            return own(ui, &mut shown.model.appearance);
        }
        shown.options_page(ui, "This computer has no touchpad or touchscreen.");
    },
};

/// Our own window manager sees the fingers itself.
#[cfg(target_os = "linux")]
fn own(ui: &mut Ui, look: &mut Appearance) {
    settings_card(ui, "Swipes to the side", None, |ui| {
        center::muted(
            ui,
            "Three or four fingers on the touchpad go to the workspace beside this one, and the windows follow them.",
        );
        switch_row(ui, "Change the workspace", &mut look.swipe_workspaces);
    });
    settings_card(ui, "Other swipes on the touchpad", None, |ui| {
        for (name, starts) in [
            ("Three fingers up", &mut look.swipe_3_up),
            ("Three fingers down", &mut look.swipe_3_down),
            ("Four fingers up", &mut look.swipe_4_up),
            ("Four fingers down", &mut look.swipe_4_down),
            ("Four fingers left", &mut look.swipe_4_left),
            ("Four fingers right", &mut look.swipe_4_right),
        ] {
            center::row(ui, name, "", |ui| {
                command_list::show(ui, name, starts, 220.);
            });
        }
        center::muted(
            ui,
            "With something for four fingers left or right, only three fingers change the workspace.",
        );
    });
    settings_card(ui, "From the edges", None, |ui| {
        center::muted(
            ui,
            "A finger drawn in from an edge of a touch screen. An app that fills the screen keeps the edges until a second swipe.",
        );
        for (name, starts) in [
            ("From the left edge", &mut look.edge_left),
            ("From the right, upper half", &mut look.edge_right_up),
            ("From the right, lower half", &mut look.edge_right_down),
            ("From the bottom edge", &mut look.edge_bottom),
        ] {
            center::row(ui, name, "", |ui| {
                command_list::show(ui, name, starts, 220.);
            });
        }
        switch_row(ui, "From the top edge", &mut look.edge_top);
        center::muted(
            ui,
            "From the top, a maximized window opens its menu and a full-screen app shows its title bar. A hidden taskbar comes back first from the bottom.",
        );
    });
}
