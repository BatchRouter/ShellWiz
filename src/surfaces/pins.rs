//! The tiles and rows of apps, files and folders, and the rows of what was
//! used lately.
use super::entries::{elide_path, entry_icon, row_background};
use super::search::Recent;
use super::*;

struct PinDrag(usize);

fn draw_pin(painter: &Painter, center: Pos2, pinned: bool, color: Color32) {
    let ink = if pinned { colors().accent } else { color };
    let stroke = Stroke::new(1.35_f32, ink);
    // Draw the two plates and central post as a tilted thumbtack.
    let point = |x: f32, y: f32| center + vec2(x - y, x + y) * std::f32::consts::FRAC_1_SQRT_2;
    let head = vec![
        point(-2.6, -6.),
        point(2.6, -6.),
        point(3., -0.8),
        point(-3., -0.8),
    ];
    let foot = vec![
        point(-3., -0.8),
        point(3., -0.8),
        point(5., 1.8),
        point(-5., 1.8),
    ];
    let fill = if pinned { ink } else { Color32::TRANSPARENT };
    for vertices in [head, foot] {
        painter.add(egui::Shape::convex_polygon(vertices, fill, stroke));
    }
    painter.line_segment([point(0., 2.), point(0., 7.5)], stroke);
}

pub(super) fn entry_button(
    ui: &Ui,
    rect: Rect,
    entry: &Entry,
    group: &Group<'_>,
    data: &View<'_>,
    selected: bool,
    pin_index: Option<usize>,
) -> Option<Action> {
    let id = (group.label, &entry.path, &entry.label);
    let tile = group.layout == GroupLayout::Tiles;
    let pinned = data.pins.iter().any(|pin| pin.path == entry.path);
    let pin = if tile {
        at(rect.right() - 25.0, rect.top() + 4.0, 21.0, 22.0)
    } else {
        at(rect.right() - 32.0, rect.center().y - 12.0, 25.0, 24.0)
    };
    let response = if pin_index.is_some() {
        control_with_sense(ui, rect, id, &entry.label, Sense::click_and_drag())
    } else {
        control(ui, rect, id, &entry.label)
    };
    let painter = ui.painter();
    row_background(
        painter,
        rect,
        &response,
        selected,
        group.layout == GroupLayout::Places,
    );
    if tile {
        entry_icon(
            painter,
            pos2(rect.center().x, rect.top() + 30.0),
            38.0,
            entry,
            data,
        );
        clipped_text(
            painter,
            at(
                rect.left() + 4.0,
                rect.bottom() - 25.0,
                rect.width() - 8.0,
                19.0,
            ),
            match entry.label.as_str() {
                "Visual Studio Code" => "VS Code",
                "Google Chrome" => "Chrome",
                "Windows Terminal" => "Terminal",
                "Microsoft Edge" => "Edge",
                "Windows PowerShell" => "PowerShell",
                other => other,
            },
            11.5,
            fonts::LABEL,
            colors().text,
            Align::Center,
        );
    } else {
        let details = group.label == "Files and folders";
        entry_icon(
            painter,
            pos2(rect.left() + 22.0, rect.center().y),
            25.0,
            entry,
            data,
        );
        clipped_text(
            painter,
            at(
                rect.left() + 43.0,
                rect.top() + if details { 4.0 } else { 0.0 },
                rect.width() - 78.0,
                if details { 19.0 } else { rect.height() },
            ),
            &entry.label,
            13.0,
            fonts::LABEL,
            colors().text,
            Align::Min,
        );
        if details {
            let path = entry
                .path
                .parent()
                .unwrap_or(&entry.path)
                .display()
                .to_string();
            let width = rect.width() - 78.0;
            let font = fonts::font(painter.ctx(), 10.5, fonts::REGULAR);
            let path = elide_path(&path, |value| {
                painter
                    .layout_no_wrap(value.to_owned(), font.clone(), colors().muted)
                    .size()
                    .x
                    <= width
            });
            clipped_text(
                painter,
                at(rect.left() + 43.0, rect.top() + 24.0, width, 14.0),
                &path,
                10.5,
                fonts::REGULAR,
                colors().muted,
                Align::Min,
            );
        }
    }

    if let Some(target) = pin_index {
        response.dnd_set_drag_payload(PinDrag(target));
        if response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if let Some(source) = response
            .dnd_hover_payload::<PinDrag>()
            .filter(|source| source.0 != target)
        {
            let x = if source.0 < target {
                rect.right() - 0.5
            } else {
                rect.left() + 0.5
            };
            painter.line_segment(
                [pos2(x, rect.top() + 6.0), pos2(x, rect.bottom() - 6.0)],
                Stroke::new(2.0_f32, colors().accent),
            );
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        if let Some(source) = response
            .dnd_release_payload::<PinDrag>()
            .filter(|source| source.0 != target && source.0 < data.pins.len())
        {
            return Some(Action::MovePin(source.0, target));
        }
    }

    let pin_label = if pinned {
        "Unpin from Start"
    } else {
        "Pin to Start"
    };
    let pin_response = control(
        ui,
        pin,
        (id, "pin"),
        &format!("{}: {}", entry.label, pin_label),
    );
    let color = if pin_response.hovered() || pin_response.has_focus() {
        colors().accent
    } else {
        colors().muted
    };
    if pin_response.hovered()
        || pin_response.has_focus()
        || response.hovered()
        || selected
        || group.layout == GroupLayout::Rows
    {
        quiet_background(painter, pin, &pin_response);
        draw_pin(painter, pin.center(), pinned, color);
    }
    if pin_response
        .on_hover_text(format!("{pin_label} (Ctrl+Enter)"))
        .clicked()
    {
        Some(Action::Pin(entry.clone()))
    } else if response
        .on_hover_text(if pin_index.is_some() {
            format!("{}\nDrag to reorder", entry.path.display())
        } else {
            entry.path.display().to_string()
        })
        .clicked()
    {
        Some(Action::Launch(entry.clone()))
    } else {
        None
    }
}

/// Whether it was clicked, and whether its actions were asked for.
pub(super) fn recent_button(
    ui: &Ui,
    rect: Rect,
    recent: &Recent,
    data: &View<'_>,
    selected: bool,
) -> (bool, bool) {
    let entry = &recent.entry;
    let label = if recent.new {
        format!("{}, new", entry.label)
    } else {
        entry.label.clone()
    };
    let response = control(ui, rect, ("recent", &entry.path), &label);
    let painter = ui.painter();
    row_background(painter, rect, &response, selected, true);
    entry_icon(
        painter,
        pos2(rect.left() + 18.0, rect.center().y),
        22.0,
        entry,
        data,
    );
    let tag = if recent.new { 34.0 } else { 0.0 };
    clipped_text(
        painter,
        at(
            rect.left() + 35.0,
            rect.top(),
            rect.width() - 41.0 - tag,
            rect.height(),
        ),
        &entry.label,
        12.5,
        fonts::LABEL,
        colors().text,
        Align::Min,
    );
    if recent.new {
        text(
            painter,
            pos2(rect.right() - 9.0, rect.center().y),
            Align2::RIGHT_CENTER,
            "New",
            11.0,
            fonts::LABEL,
            colors().accent,
        );
    }
    let response = response.on_hover_text(entry.path.display().to_string());
    (response.clicked(), response.secondary_clicked())
}
