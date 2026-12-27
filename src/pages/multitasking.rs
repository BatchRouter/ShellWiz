//! How windows and workspaces behave.
#[cfg(any(target_os = "linux", windows))]
mod corners;

use super::Shown;
use crate::{
    Action, center,
    window_sets::{self, Wish},
};
#[cfg(target_os = "linux")]
use crate::{
    desktop::switch_row,
    model::{Appearance, NewWindows},
};
#[cfg(target_os = "linux")]
use eframe::egui::ComboBox;
use eframe::egui::{Id, Margin, Rect, TextEdit, Ui, pos2, vec2};
use wiz_ui::{Button, CONTROL_HEIGHT, Icon, settings::settings_card};

pub const PAGE: super::Page = super::Page {
    id: "multitasking",
    title: "Windows & workspaces",
    words: "title bar buttons snap assist tiling focus alt tab switcher corners hot effects animations placement rules sets sessions",
    rows: &[
        #[cfg(target_os = "linux")]
        ASSIST,
        #[cfg(target_os = "linux")]
        SNAP,
        #[cfg(target_os = "linux")]
        STICK,
        #[cfg(target_os = "linux")]
        OPEN,
        #[cfg(any(target_os = "linux", windows))]
        CORNERS,
        "Sets of windows",
        "Apps that open in their own place",
    ],
    show,
};

#[cfg(target_os = "linux")]
const ASSIST: &str = "Offer the other windows for the free side";
#[cfg(target_os = "linux")]
const SNAP: &str = "Snap windows at the screen edges";
#[cfg(target_os = "linux")]
const STICK: &str = "Windows stick to each other";
#[cfg(target_os = "linux")]
const OPEN: &str = "New windows open";

#[cfg(any(target_os = "linux", windows))]
const CORNERS: &str = "Screen corners";

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    #[cfg(target_os = "linux")]
    {
        settings_card(ui, "A window on one side of the screen", None, |ui| {
            let assist = &mut shown.model.appearance.snap_assist;
            switch_row(ui, ASSIST, assist);
        });
        if crate::session::own() && crate::wm::ours::get().is_some() {
            settings_card(ui, "Snapping and new windows", None, |ui| {
                placing(ui, &mut shown.model.appearance);
            });
        }
    }
    #[cfg(any(target_os = "linux", windows))]
    marked(ui, CORNERS, |ui| {
        corners::show(ui, &mut shown.model.appearance);
    });
    let saved = window_sets::saved();
    let mut wish = None;
    marked(ui, "Sets of windows", |ui| wish = sets(ui, &saved));
    marked(ui, "Apps that open in their own place", |ui| {
        wish = rules(ui, &saved).or(wish.take())
    });
    if let Some(wish) = wish {
        shown.action = Some(Action::Windows(wish));
    }
    #[cfg(target_os = "linux")]
    shown.options_page(ui, "This desktop does not have more of these settings.");
}

/// A card that search can point at.
fn marked(ui: &mut Ui, title: &'static str, add: impl FnOnce(&mut Ui)) {
    let top = ui.next_widget_position();
    settings_card(ui, title, None, add);
    let end = pos2(ui.max_rect().right(), ui.min_rect().bottom());
    crate::mark::show(ui, "", title, Rect::from_min_max(top, end));
}

/// The sets that are saved, and a new one.
fn sets(ui: &mut Ui, saved: &window_sets::Saved) -> Option<Wish> {
    let mut wish = None;
    center::muted(
        ui,
        "Saves which windows are open and where. Opening a set moves windows that are open and starts the others.",
    );
    let id = Id::new("name of a new set");
    let mut name: String = ui.data(|data| data.get_temp(id)).unwrap_or_default();
    let known = saved.set(name.trim()).is_some();
    ui.horizontal(|ui| {
        let label = if known {
            "Save again"
        } else {
            "Save open windows"
        };
        let button = Button::secondary(Icon::Copy, label);
        let room = (ui.available_width() - 190.).clamp(90., 260.);
        let field = TextEdit::singleline(&mut name)
            .hint_text("Name, if you like")
            .margin(Margin::symmetric(10, 4))
            .vertical_align(eframe::egui::Align::Center);
        let field = ui.add_sized(vec2(room, CONTROL_HEIGHT), field);
        let entered =
            field.lost_focus() && ui.input(|input| input.key_pressed(eframe::egui::Key::Enter));
        if ui.add(button).clicked() || entered {
            wish = Some(Wish::Save(Some(std::mem::take(&mut name))));
        }
    });
    ui.data_mut(|data| data.insert_temp(id, name));
    for set in &saved.sets {
        ui.push_id(&set.name, |ui| {
            center::row(ui, &set.name, &set.apps(), |ui| {
                if ui.add(Button::secondary(Icon::Trash, "Remove")).clicked() {
                    wish = Some(Wish::Remove(set.name.clone()));
                }
                if ui.add(Button::secondary(Icon::Open, "Open")).clicked() {
                    wish = Some(Wish::Open(set.name.clone()));
                }
            });
        });
    }
    wish
}

fn rules(ui: &mut Ui, saved: &window_sets::Saved) -> Option<Wish> {
    let mut wish = None;
    if saved.rules.is_empty() {
        let text = format!(
            "None. Put a window where you want it and choose “{}” in its menu.",
            window_sets::KEEP
        );
        center::muted(ui, &text);
    }
    for rule in &saved.rules {
        ui.push_id(&rule.app, |ui| {
            center::row(ui, &rule.name, &window_sets::says(&rule.manner), |ui| {
                if ui.add(Button::secondary(Icon::Close, "Forget")).clicked() {
                    wish = Some(Wish::Forget(rule.app.clone()));
                }
            });
        });
    }
    wish
}

/// Other desktops keep these themselves.
#[cfg(target_os = "linux")]
fn placing(ui: &mut Ui, look: &mut Appearance) {
    switch_row(ui, SNAP, &mut look.snap_edges);
    center::row(ui, STICK, "Hold Ctrl for one move without it.", |ui| {
        let mut within = f64::from(look.stick_within);
        let slider = wiz_ui::Slider::new(&mut within, 0.0..=40.0).step(5.0);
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
