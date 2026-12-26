//! Wallpaper, icons and widgets.
use super::Shown;
use crate::{
    art,
    sketch::{self, Part},
};
#[cfg(target_os = "linux")]
use crate::{
    desktop::{can_replace, own_session, switch_row},
    model::{Appearance, IconSize, IconSort, Model},
};
use eframe::egui::Ui;
use wiz_ui::settings::settings_card;

pub const PAGE: super::Page = super::Page {
    id: "desktop",
    title: "Desktop",
    words: "wallpaper background picture photo silk dunes aurora paper lake contours glass orbit folds rain tide dusk glacier clock widget storage folders shortcuts",
    rows: if cfg!(target_os = "linux") {
        &[
            "Files, drives and Trash",
            "Folder shortcuts",
            "Icon size",
            "Sort icons",
            "Stack by kind",
            "Clock",
            "System load",
            "Storage space",
            "Calendar",
            "Edit widgets",
            "A plain color",
            "A folder in turn",
            "One for each display",
            "Our pictures",
        ]
    } else {
        &["Our pictures", "Clock", "Folder shortcuts", "Storage space"]
    },
    show,
};

fn show(ui: &mut Ui, shown: &mut Shown<'_>) {
    #[cfg(target_os = "linux")]
    let in_use = shown.model.appearance.own_picture;
    #[cfg(target_os = "linux")]
    if shown
        .state::<super::background::Background>()
        .show(ui, in_use)
    {
        shown.model.appearance.own_picture = true;
    }
    #[cfg(target_os = "linux")]
    if behind_icons(ui, shown.model) {
        let in_use = shown.model.appearance.own_picture;
        let cards = shown.state::<super::our_pictures::Pictures>();
        if cards.show(ui, in_use).is_some() {
            shown.model.appearance.own_picture = true;
        }
        icons_and_widgets(ui, &mut shown.model.appearance);
    }
    #[cfg(not(target_os = "linux"))]
    {
        let m = &mut *shown.model;
        settings_card(
            ui,
            "Wallpaper",
            Some("Changes the wallpaper on the separate desktop."),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (index, label) in art::THEMES.into_iter().enumerate() {
                        if wiz_ui::radio_value(ui, &mut m.theme, index, label).clicked()
                            && let Err(error) = crate::wallpapers::choice::remove()
                        {
                            crate::log(&error);
                        }
                    }
                });
            },
        );
        shown
            .state::<super::our_pictures::Pictures>()
            .show(ui, true);
        let m = &mut *shown.model;
        settings_card(ui, "Desktop widgets", None, |ui| {
            let look = &mut m.appearance;
            sketch::switch_row(ui, "Clock", look, Part::Clock, |look| {
                &mut look.desktop_clock
            });
            sketch::switch_row(ui, "Folder shortcuts", look, Part::Shortcuts, |look| {
                &mut look.desktop_shortcuts
            });
            sketch::switch_row(ui, "Storage space", look, Part::Storage, |look| {
                &mut look.storage
            });
        });
    }
}

/// False where the desktop that draws is not ours.
#[cfg(target_os = "linux")]
fn behind_icons(ui: &mut Ui, m: &mut Model) -> bool {
    let look = &mut m.appearance;
    if !own_session() && can_replace() {
        settings_card(ui, "Icons and widgets", None, |ui| {
            switch_row(ui, "Show them on the desktop", &mut look.own_desktop);
            if !look.own_desktop {
                ui.weak("The desktop that came with this system is in use. It shows a picture, but no plain color, folder in turn or picture for each display.");
            }
        });
        if !look.own_desktop {
            return false;
        }
    } else if !own_session() {
        return false;
    }
    settings_card(ui, "Behind the icons", None, |ui| {
        ui.horizontal_wrapped(|ui| {
            wiz_ui::radio_value(ui, &mut look.own_picture, true, "Your picture");
            for (index, label) in art::THEMES.into_iter().enumerate() {
                let mut chosen = (!look.own_picture).then_some(m.theme);
                if wiz_ui::radio_value(ui, &mut chosen, Some(index), label).changed() {
                    look.own_picture = false;
                    m.theme = index;
                }
            }
        });
    });
    true
}

#[cfg(target_os = "linux")]
fn icons_and_widgets(ui: &mut Ui, look: &mut Appearance) {
    settings_card(ui, "Icons", None, |ui| {
        sketch::switch_row(ui, "Files, drives and Trash", look, Part::Files, |look| {
            &mut look.desktop_files
        });
        sketch::switch_row(ui, "Folder shortcuts", look, Part::Shortcuts, |look| {
            &mut look.desktop_shortcuts
        });
        icon_choices(ui, look);
    });
    settings_card(ui, "Widgets", None, |ui| {
        sketch::switch_row(ui, "Clock", look, Part::Clock, |look| {
            &mut look.desktop_clock
        });
        sketch::switch_row(ui, "System load", look, Part::Load, |look| {
            &mut look.desktop_system
        });
        sketch::switch_row(ui, "Storage space", look, Part::Storage, |look| {
            &mut look.storage
        });
        sketch::switch_row(ui, "Calendar", look, Part::Calendar, |look| {
            &mut look.desktop_calendar
        });
        let edit = wiz_ui::Button::secondary(wiz_ui::Icon::Grid, "Edit widgets");
        let edit = ui.add(edit);
        crate::mark::show(ui, "", "Edit widgets", edit.rect);
        if edit.clicked() {
            crate::widgets::ask_to_edit();
        }
    });
}

#[cfg(target_os = "linux")]
fn icon_choices(ui: &mut Ui, look: &mut Appearance) {
    const WIDTH: f32 = 104.;
    ui.add_space(8.);
    ui.label("Icon size");
    let row = ui.horizontal_wrapped(|ui| {
        for (icon_size, label) in [
            (IconSize::Small, "Small"),
            (IconSize::Normal, "Normal"),
            (IconSize::Large, "Large"),
        ] {
            let with = Appearance { icon_size, ..*look };
            if sketch::choice(ui, &with, look.icon_size == icon_size, label, WIDTH) {
                look.icon_size = icon_size;
            }
        }
    });
    crate::mark::show(ui, "", "Icon size", row.response.rect);
    ui.add_space(8.);
    ui.label("Sort icons");
    let row = ui.horizontal_wrapped(|ui| {
        for (icon_sort, label) in [
            (IconSort::ByHand, "By hand"),
            (IconSort::Name, "Name"),
            (IconSort::Kind, "Kind"),
            (IconSort::Changed, "Date changed"),
            (IconSort::Size, "Size"),
        ] {
            let with = Appearance {
                icon_sort,
                icon_stacks: false,
                ..*look
            };
            if sketch::choice(ui, &with, look.icon_sort == icon_sort, label, WIDTH) {
                look.icon_sort = icon_sort;
            }
        }
    });
    crate::mark::show(ui, "", "Sort icons", row.response.rect);
    sketch::switch_row(ui, "Stack by kind", look, Part::Icons, |look| {
        &mut look.icon_stacks
    });
    if look.icon_stacks && look.icon_sort == IconSort::ByHand {
        ui.weak("Stacks are kept in order of name.");
    }
}
