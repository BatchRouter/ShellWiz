//! The settings window and what its pages show.
use super::*;
pub fn settings(ui: &mut Ui, m: &mut Model, views: &mut crate::settings::Views) -> Option<Action> {
    let ctx = ui.ctx().clone();
    let rect = ui.max_rect();
    let p = ui.painter().clone();
    p.rect_filled(rect, 0, colors().panel);
    let x = rect.left() + 20.;
    let right = rect.right() - 20.;
    let top = rect.top() + 19.;
    let pos = |n: f32| pos2(x, top + n);
    let hint = m
        .status
        .as_ref()
        .map_or("Ctrl+F   Search settings", |(message, _)| message);
    wiz_ui::Header::new(Product::ShellWiz)
        .window()
        .title(crate::settings::TITLE)
        .show_inside(ui, |bar| {
            bar.trailing(|ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(hint)
                            .font(font(&ctx, 12., REGULAR))
                            .color(colors().muted),
                    )
                    .truncate(),
                )
            });
        });
    let before = m.appearance;
    let old_wallpaper = m.theme;
    let old_indexed = m.indexed;
    let row_y = rect.bottom() - 52.;
    let footer = Rect::from_min_size(pos2(x, row_y), vec2(right - x, 36.));
    let body = Rect::from_min_max(pos(45.), pos2(right, row_y - 16.));
    let mut page = crate::region(ui, body, "settings-pages");
    if body.height() < 400. {
        page.spacing_mut().item_spacing.y = 3.0;
    }
    let mut state = std::mem::take(&mut m.settings);
    let mut action = None;
    let mut go = None;
    let mut active = "";
    let height = body.height();
    wiz_ui::settings::grouped_settings_view(&mut page, &mut state, GROUPS, |ui, id| {
        #[cfg(not(target_os = "linux"))]
        use crate::system_controls::Section;
        use wiz_ui::settings::settings_card;
        active = GROUPS
            .iter()
            .flat_map(|(_, pages)| *pages)
            .find(|page| page.id == id)
            .map_or("", |page| page.id);
        match id {
            "home" => go = crate::machine::home(ui),
            "network" => {
                #[cfg(target_os = "linux")]
                {
                    views.pages.connections.switches(ui);
                    if views.pages.connections.take_radios_changed() {
                        views.radios_changed();
                    }
                }
                views.show(ui, id);
                #[cfg(target_os = "linux")]
                {
                    if let Some(ssid) = views.wanted_company() {
                        views.pages.connections.join_company(ui, ssid);
                    }
                    views.pages.connections.show(ui);
                }
            }
            "sound" => {
                #[cfg(target_os = "linux")]
                let height = {
                    let top = ui.next_widget_position().y;
                    views.pages.sound_devices.show(ui);
                    height - (ui.next_widget_position().y - top)
                };
                let area = Rect::from_min_size(
                    ui.next_widget_position(),
                    vec2(ui.available_width(), (height - 44.).max(200.)),
                );
                views.show(&mut crate::region(ui, area, id), id);
                ui.advance_cursor_after_rect(area);
                #[cfg(target_os = "linux")]
                views.pages.options.show(ui, active);
            }
            #[cfg(target_os = "linux")]
            "mouse" | "access" => views.pages.options.show(ui, active),
            #[cfg(not(target_os = "linux"))]
            "mouse" => views.system.show(ui, Section::Mouse),
            "keyboard" => {
                #[cfg(target_os = "linux")]
                {
                    views.pages.layouts.show(ui);
                    views.pages.options.show(ui, active);
                }
                #[cfg(not(target_os = "linux"))]
                views.system.show(ui, Section::Keyboard);
            }
            #[cfg(not(target_os = "linux"))]
            "access" => views.system.show(ui, Section::Accessibility),
            #[cfg(not(target_os = "linux"))]
            "power" => views.system.show(ui, Section::Power),
            "display" => {
                #[cfg(target_os = "linux")]
                views.pages.monitors.show(ui);
                // The older page is for desktops without the display service.
                #[cfg(target_os = "linux")]
                let older = !views.pages.monitors.available();
                #[cfg(not(target_os = "linux"))]
                let older = true;
                if older {
                    views.machine.show(ui, id);
                }
                #[cfg(target_os = "linux")]
                views.pages.options.show(ui, active);
            }
            "storage" | "about" | "windows" => views.machine.show(ui, id),
            "themes" => {
                themes(ui, m);
                #[cfg(target_os = "linux")]
                {
                    views.pages.look.show(ui);
                    views.pages.options.show(ui, active);
                }
            }
            "shell" => {
                if crate::replacement::settings(ui, m) {
                    action = Some(Action::Session);
                }
                #[cfg(target_os = "linux")]
                views.pages.options.show(ui, active);
            }
            "taskbar" => {
                settings_card(ui, "Start button", None, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (mark, label) in [
                            (StartMark::Tiles, "Tiles"),
                            (StartMark::Spark, "Spark"),
                            (StartMark::Wiz, "Wiz"),
                        ] {
                            let selected = m.appearance.start_mark == mark;
                            let (area, res) =
                                ui.allocate_exact_size(vec2(90., 32.), Sense::click());
                            res.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::WidgetType::RadioButton,
                                    true,
                                    selected,
                                    label,
                                )
                            });
                            choice_frame(ui, area, &res, selected);
                            art::start_mark(
                                ui.painter(),
                                Rect::from_center_size(
                                    area.left_center() + vec2(18., 0.),
                                    Vec2::splat(18.),
                                ),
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
            "icons" => {
                settings_card(
                    ui,
                    "Icon style",
                    Some("Applies to the taskbar, Start, search, tray apps and separate desktop."),
                    |ui| {
                        wiz_ui::radio_value(ui, &mut m.appearance.sunset_icons, true, "Wiz Sunset");
                        ui.horizontal_wrapped(|ui| {
                            for id in [
                                "explorer",
                                "photos",
                                "calculator",
                                "terminal",
                                "paint",
                                "settings",
                                "folder-downloads",
                                "file-pdf",
                            ] {
                                let (area, _) =
                                    ui.allocate_exact_size(Vec2::splat(28.), Sense::hover());
                                crate::sunset::paint(ui.painter(), area, id);
                            }
                        });
                        wiz_ui::radio_value(
                            ui,
                            &mut m.appearance.sunset_icons,
                            false,
                            if cfg!(windows) {
                                "Windows defaults"
                            } else {
                                "System defaults"
                            },
                        );
                    },
                );
                ui.label("Wiz Sunset keeps the original artwork for other apps and adds a tinted background.");
            }
            "clock" => {
                settings_card(
                    ui,
                    "Time format",
                    Some("Choose how the taskbar and desktop display the time."),
                    |ui| {
                        #[cfg(target_os = "linux")]
                        let before = m.appearance.clock_12h;
                        switch_row(ui, "Show date", &mut m.appearance.show_date);
                        ui.horizontal_wrapped(|ui| {
                            wiz_ui::radio_value(ui, &mut m.appearance.clock_12h, true, "12 hours");
                            wiz_ui::radio_value(ui, &mut m.appearance.clock_12h, false, "24 hours");
                        });
                        #[cfg(target_os = "linux")]
                        if before != m.appearance.clock_12h {
                            views.pages.date_time.use_12_hours(m.appearance.clock_12h);
                        }
                    },
                );
                #[cfg(target_os = "linux")]
                {
                    views.pages.date_time.show(ui);
                    views.pages.options.show(ui, active);
                }
            }
            "desktop" => {
                #[cfg(target_os = "linux")]
                views.pages.background.show(ui);
                #[cfg(target_os = "linux")]
                desktop_choices(ui, m);
                #[cfg(not(target_os = "linux"))]
                {
                    settings_card(
                        ui,
                        "Wallpaper",
                        Some("Changes the wallpaper on the separate desktop."),
                        |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (index, label) in art::THEMES.into_iter().enumerate() {
                                    wiz_ui::radio_value(ui, &mut m.theme, index, label);
                                }
                            });
                        },
                    );
                    settings_card(ui, "Desktop widgets", None, |ui| {
                        switch_row(ui, "Clock", &mut m.appearance.desktop_clock);
                        switch_row(ui, "Folder shortcuts", &mut m.appearance.desktop_shortcuts);
                        switch_row(ui, "Storage space", &mut m.appearance.storage);
                    });
                }
            }
            "shortcuts" => {
                #[cfg(target_os = "linux")]
                views.pages.shortcuts.show(ui);
                #[cfg(not(target_os = "linux"))]
                settings_card(
                    ui,
                    "Keyboard shortcuts",
                    Some("Change shortcuts and check for conflicts in KeyWiz."),
                    |ui| {
                        if ui.button("Open KeyWiz").clicked() {
                            action = Some(Action::KeyWiz);
                        }
                    },
                );
                settings_card(ui, "SearchWiz", None, |ui| {
                    if m.file_search {
                        switch_row(ui, "SearchWiz file results", &mut m.indexed);
                        ui.weak("Search the local filename index in Start.");
                    } else {
                        ui.weak("Install SearchWiz to include file results in Start.");
                    }
                });
                if cfg!(windows) && m.shared {
                    settings_card(
                        ui,
                        "Window snapping",
                        Some("Asks for layouts without suggestions for the next window."),
                        |ui| {
                            if ui.button("Windows snap settings").clicked() {
                                action = Some(Action::Multitasking);
                            }
                        },
                    );
                }
            }
            #[cfg(target_os = "linux")]
            _ => views.pages.show(ui, active),
            #[cfg(not(target_os = "linux"))]
            _ => {}
        }
    });
    views.retain(active);
    m.settings = if let Some(id) = go {
        wiz_ui::settings::SettingsState::on_page(id)
    } else {
        state
    };
    let button_width = ((footer.width() - 16.) / 3.).min(184.);
    let reset_rect = Rect::from_min_size(footer.min, vec2(button_width, 36.));
    let reset_pins = reset_rect.translate(vec2(button_width + 8., 0.));
    let leave = Rect::from_min_size(
        pos2(footer.right() - button_width, row_y),
        vec2(button_width, 36.),
    );
    if control(ui, reset_rect, "Reset appearance", Icon::Refresh, false) {
        m.appearance = crate::model::Appearance {
            replace_taskbar: m.appearance.replace_taskbar,
            ..Default::default()
        };
        m.theme = 0;
        m.choose_colors(&ctx, Some(Product::CoreWiz));
        if m.theme_error.is_none() {
            m.message("Appearance restored.");
        }
    }
    if before != m.appearance || old_wallpaper != m.theme || old_indexed != m.indexed {
        m.save();
    }
    if control(ui, reset_pins, "Restore pins", Icon::Refresh, false) {
        m.reset_pins();
        m.message("Default pins restored.");
    }
    let (label, icon, leave_action) = if own_session() {
        ("Sign out", Icon::Back, Action::Exit)
    } else if m.session {
        ("Return to Windows", Icon::Back, Action::Exit)
    } else if m.shared || cfg!(not(windows)) {
        ("Exit taskbar", Icon::Close, Action::Exit)
    } else {
        ("Separate desktop…", Icon::Forward, Action::Session)
    };
    if control(ui, leave, label, icon, m.session) {
        return Some(leave_action);
    }
    action
}
