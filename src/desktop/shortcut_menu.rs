//! The panel with desktop shortcuts.
use super::*;
struct Shortcut<'a> {
    label: &'a str,
    icon: Icon,
    accent: C,
    action: Option<Action>,
}

pub fn shortcuts(ui: &mut Ui, data: &View<'_>) -> Option<Action> {
    let surface = ui.max_rect();
    let painter = ui.painter();
    painter.rect(
        surface,
        12,
        colors().panel,
        Stroke::new(1.0_f32, colors().line),
        StrokeKind::Inside,
    );
    painter.text(
        surface.left_top() + vec2(17., 15.),
        Align2::LEFT_TOP,
        "Desktop shortcuts",
        font(ui.ctx(), 16., HEADING),
        colors().text,
    );
    if data.shared {
        painter.text(
            surface.left_top() + vec2(17., 36.),
            Align2::LEFT_TOP,
            format!("Using your {} desktop", shellwiz::OS),
            font(ui.ctx(), 12., REGULAR),
            colors().muted,
        );
    }
    let footer_top = surface.bottom() - 45.;
    painter.hline(
        surface.x_range().shrink(12.),
        footer_top,
        Stroke::new(1.0_f32, colors().line),
    );

    let catalog_entry = |name| {
        data.apps
            .iter()
            .find(|entry| entry.label.eq_ignore_ascii_case(name))
            .cloned()
            .map(Action::Launch)
    };
    let manager = shellwiz::catalog::task_manager(data.apps);
    let shortcuts = [
        Shortcut {
            label: "FileWiz",
            icon: Icon::Folder,
            accent: colors().accent,
            action: catalog_entry("FileWiz").or_else(home_folder),
        },
        Shortcut {
            label: "Snap layouts",
            icon: Icon::Map,
            accent: colors().accent,
            action: Some(Action::SnapLayouts),
        },
        Shortcut {
            label: "Settings",
            icon: Icon::Settings,
            accent: colors().accent,
            action: Some(Action::Settings),
        },
        Shortcut {
            label: "KeyWiz",
            icon: Icon::Code,
            accent: colors().accent,
            action: Some(Action::KeyWiz),
        },
        Shortcut {
            label: manager.map_or("Task Manager", |entry| &entry.label),
            icon: Icon::Application,
            accent: colors().accent,
            action: manager.cloned().map(Action::Launch),
        },
        Shortcut {
            label: "Windows tray",
            icon: Icon::More,
            accent: colors().accent,
            action: Some(Action::WindowsTray),
        },
        Shortcut {
            label: "Snap settings",
            icon: Icon::Settings,
            accent: colors().accent,
            action: Some(Action::Multitasking),
        },
    ];
    let shortcuts: Vec<_> = shortcuts
        .into_iter()
        .filter(|item| {
            (cfg!(windows) && data.shared)
                || !matches!(
                    item.action,
                    Some(Action::WindowsTray | Action::Multitasking)
                )
        })
        .collect();
    let body = Rect::from_min_max(
        surface.left_top() + vec2(11., if data.shared { 56. } else { 43. }),
        pos2(surface.right() - 11., footer_top - 3.),
    );
    if body.height() > 0. {
        let action = ui
            .scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(body));
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
                egui::ScrollArea::vertical()
                    .id_salt("shortcuts")
                    .max_height(body.height())
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let width = ui.available_width() - 7.;
                        let columns = if width >= 304. { 2 } else { 1 };
                        let gap = 6.;
                        let tile_width = (width - (columns - 1) as f32 * gap) / columns as f32;
                        let mut action = None;
                        for row in shortcuts.chunks(columns) {
                            let (slot, _) =
                                ui.allocate_exact_size(vec2(width, 37.), Sense::hover());
                            for (column, item) in row.iter().enumerate() {
                                let rect = Rect::from_min_size(
                                    slot.min + vec2(column as f32 * (tile_width + gap), 0.),
                                    vec2(tile_width, 32.),
                                );
                                if ui.is_rect_visible(rect) && shortcut_button(ui, rect, item, None)
                                {
                                    action = item.action.clone();
                                }
                            }
                        }
                        action
                    })
                    .inner
            })
            .inner;
        if action.is_some() {
            return action;
        }
    }

    let (label, icon, hint) = if own_session() {
        ("Sign out", Icon::Back, None)
    } else if data.session {
        ("Return to Windows", Icon::Back, Some("Ctrl+Alt+F11"))
    } else if data.shared {
        (
            "Exit taskbar",
            Icon::Close,
            cfg!(windows).then_some("Show Windows taskbar"),
        )
    } else {
        ("Exit taskbar", Icon::Close, None)
    };
    let exit = Shortcut {
        label,
        icon,
        accent: colors().muted,
        action: Some(Action::Exit),
    };
    let row = Rect::from_min_size(
        pos2(surface.left() + 11., footer_top + 6.),
        vec2(surface.width() - 22., 34.),
    );
    let hint = hint.filter(|_| surface.width() >= 270.);
    shortcut_button(ui, row, &exit, hint).then_some(Action::Exit)
}

fn shortcut_button(ui: &Ui, rect: Rect, item: &Shortcut<'_>, hint: Option<&str>) -> bool {
    let available = item.action.is_some();
    let response = ui.interact(
        rect,
        ui.id().with(item.label),
        if available {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, available, item.label));
    let painter = ui.painter();
    let emphasized = available && (response.hovered() || response.has_focus());
    painter.rect(
        rect,
        7,
        if emphasized {
            colors().hover
        } else {
            colors().panel
        },
        Stroke::new(
            1.0_f32,
            if response.has_focus() {
                colors().accent
            } else {
                colors().line
            },
        ),
        StrokeKind::Inside,
    );
    let tint = if available {
        item.accent
    } else {
        colors().line
    };
    icons::paint(
        painter,
        Rect::from_center_size(rect.left_center() + vec2(16.5, 0.), Vec2::splat(18.)),
        item.icon,
        tint,
        tint,
    );
    painter.with_clip_rect(rect.shrink(5.)).text(
        rect.left_center() + vec2(32., 0.),
        Align2::LEFT_CENTER,
        item.label,
        font(ui.ctx(), 12.5, LABEL),
        if available {
            colors().text
        } else {
            colors().muted
        },
    );
    if let Some(hint) = hint {
        painter.text(
            rect.right_center() - vec2(10., 0.),
            Align2::RIGHT_CENTER,
            hint,
            font(ui.ctx(), 11., REGULAR),
            colors().muted,
        );
    }
    if !available {
        response.on_hover_text("Unavailable in the app catalog");
        false
    } else {
        response.clicked()
    }
}
