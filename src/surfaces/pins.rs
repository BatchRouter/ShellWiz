//! The tiles and rows of apps, files and folders, and the rows of what was
//! used lately.
use super::entries::{elide_path, entry_icon, row_background};
use super::search::{FolderTile, Recent};
use super::*;
use crate::model::folders::{self, FolderEdit};

/// What is in the hand.
pub(super) struct PinDrag {
    /// Its number in the pinned list.
    pin: usize,
    pub(super) path: std::path::PathBuf,
    /// Only an app goes into a folder.
    app: bool,
}

/// Where a tile can be taken from, and whether others can be dropped there.
#[derive(Clone, Copy)]
pub(super) enum Held {
    No,
    /// In the grid, at this number of the pinned list.
    Grid(usize),
    /// In an open folder, from which it can only be taken out.
    InFolder(usize),
}

/// What letting go here does.
#[derive(Debug, PartialEq, Eq)]
enum Drop {
    Move,
    Group,
}

/// The middle of a tile, half as wide and half as high, groups. All the rest
/// moves, so that moving stays the easy thing.
fn drop_at(rect: Rect, pointer: Pos2, groups: bool) -> Drop {
    let middle = Rect::from_center_size(rect.center(), rect.size() * 0.5);
    if groups && middle.contains(pointer) {
        Drop::Group
    } else {
        Drop::Move
    }
}

/// Shows what will happen to the tile in the hand, and does it when let go.
/// `group` is the app that a new or grown folder is known by.
fn drop_on(
    ui: &Ui,
    response: &Response,
    rect: Rect,
    target: usize,
    group: Option<&std::path::Path>,
) -> Option<Action> {
    let source = response.dnd_hover_payload::<PinDrag>()?;
    let pointer = ui.input(|input| input.pointer.interact_pos())?;
    if source.pin == target {
        return None;
    }
    let group = group.filter(|_| source.app);
    let drop = drop_at(rect, pointer, group.is_some());
    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    // Above the tiles that are drawn after this one.
    let painter = ui.painter();
    if drop == Drop::Group {
        painter.rect_stroke(
            rect.shrink(2.0),
            9.0,
            Stroke::new(2.0_f32, colors().accent),
            StrokeKind::Inside,
        );
        let badge = square(rect.left_top() + vec2(13.0, 13.0), 20.0);
        painter.rect_filled(badge, 5.0, colors().accent);
        icon(painter, badge.center(), 13.0, Icon::Folder, colors().bg);
    } else {
        let x = if source.pin < target {
            rect.right() - 0.5
        } else {
            rect.left() + 0.5
        };
        painter.line_segment(
            [pos2(x, rect.top() + 6.0), pos2(x, rect.bottom() - 6.0)],
            Stroke::new(2.0_f32, colors().accent),
        );
    }
    let source = response.dnd_release_payload::<PinDrag>()?;
    match (drop, group) {
        (Drop::Group, Some(onto)) => {
            let (app, onto) = (source.path.clone(), onto.to_owned());
            folders::ask(ui.ctx(), FolderEdit::Join { app, onto });
            None
        }
        _ => Some(Action::MovePin(source.pin, target)),
    }
}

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
    held: Held,
) -> Option<Action> {
    let id = (group.label, &entry.path, &entry.label);
    let tile = group.layout == GroupLayout::Tiles;
    let pinned = data.pins.iter().any(|pin| pin.path == entry.path);
    let full = size::full(data.appearance);
    let pin = if tile && full {
        at(rect.right() - 42.0, rect.top() + 2.0, 40.0, 40.0)
    } else if tile {
        at(rect.right() - 25.0, rect.top() + 4.0, 21.0, 22.0)
    } else if full {
        at(rect.right() - 42.0, rect.center().y - 20.0, 40.0, 40.0)
    } else {
        at(rect.right() - 32.0, rect.center().y - 12.0, 25.0, 24.0)
    };
    let (middle, side, letters) = if full {
        (48.0, 56.0, 13.0)
    } else {
        (30.0, 38.0, 11.5)
    };
    let movable = !matches!(held, Held::No);
    let response = if movable {
        control_with_sense(ui, rect, id, &entry.label, Sense::click_and_drag())
    } else {
        control(ui, rect, id, &entry.label)
    };
    let painter = ui.painter();
    row_background(painter, rect, &response, selected, false);
    if tile {
        entry_icon(
            painter,
            pos2(rect.center().x, rect.top() + middle),
            side,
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
            letters,
            fonts::LABEL,
            colors().text,
            Align::Center,
        );
    } else {
        let details = group.label == "Files and folders"
            || (group.label == search::KEPT && entry.kind != Kind::App);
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

    let mut dropped = None;
    if let Held::Grid(at) | Held::InFolder(at) = held {
        response.dnd_set_drag_payload(PinDrag {
            pin: at,
            path: entry.path.clone(),
            app: entry.kind == Kind::App,
        });
        if response.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
    }
    if let Held::Grid(at) = held {
        let group = (entry.kind == Kind::App).then_some(entry.path.as_path());
        dropped = drop_on(ui, &response, rect, at, group);
    }

    if let Held::Grid(at) = held
        && response.has_focus()
    {
        let step = ui.input_mut(|input| {
            let back = input.consume_key(Modifiers::CTRL, Key::ArrowLeft);
            let on = input.consume_key(Modifiers::CTRL, Key::ArrowRight);
            (back || on).then_some(if back { -1 } else { 1 })
        });
        let to = step.and_then(|step| super::strip::neighbor(at, step, data.pins.len()));
        dropped = to.map(|to| Action::MovePin(at, to)).or(dropped);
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
    if dropped.is_some() {
        dropped
    } else if pin_response
        .on_hover_text(format!("{pin_label} (Ctrl+Enter)"))
        .clicked()
    {
        Some(Action::Pin(entry.clone()))
    } else if response
        .on_hover_text(if movable {
            format!("{}\nDrag to move", entry.path.display())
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
    row_background(painter, rect, &response, selected, false);
    entry_icon(
        painter,
        pos2(rect.left() + 18.0, rect.center().y),
        22.0,
        entry,
        data,
    );
    // Two fifths of the row say where it is and when it was used.
    let (from, room) = (rect.left() + 41.0, rect.width() - 50.0);
    let name = if recent.new { 0.8 } else { 0.6 };
    clipped_text(
        painter,
        at(from, rect.top(), room * name - 12.0, rect.height()),
        &entry.label,
        13.0,
        fonts::LABEL,
        colors().text,
        Align::Min,
    );
    let (note, color) = if recent.new {
        ("New".to_owned(), colors().accent)
    } else {
        (recent.note(), colors().muted)
    };
    clipped_text(
        painter,
        at(
            from + room * name,
            rect.top(),
            room * (1.0 - name),
            rect.height(),
        ),
        &note,
        12.0,
        fonts::REGULAR,
        color,
        Align::Max,
    );
    let response = response.on_hover_text(entry.path.display().to_string());
    (response.clicked(), response.secondary_clicked())
}

/// Up to four small icons in a square, and the name under it. Whether it was
/// clicked, and the move that a drop asks for.
pub(super) fn folder_button(
    ui: &Ui,
    rect: Rect,
    folder: &FolderTile,
    data: &View<'_>,
    selected: bool,
) -> (bool, Option<Action>) {
    let first = &folder.apps[0].path;
    let label = format!("{}, folder", folder.title);
    let id = ("folder", first);
    let response = control_with_sense(ui, rect, id, &label, Sense::click_and_drag());
    let painter = ui.painter();
    row_background(painter, rect, &response, selected, false);
    let size = (rect.width() * 0.55).min(rect.height() - 36.0);
    let frame = square(pos2(rect.center().x, rect.top() + 8.0 + size * 0.5), size);
    panel(painter, frame, 10.0, colors().surface, colors().line);
    let step = size * 0.23;
    for (number, app) in folder.apps.iter().take(4).enumerate() {
        let x = if number % 2 == 0 { -step } else { step };
        let y = if number < 2 { -step } else { step };
        entry_icon(painter, frame.center() + vec2(x, y), step * 1.7, app, data);
    }
    clipped_text(
        painter,
        at(
            rect.left() + 4.0,
            rect.bottom() - 25.0,
            rect.width() - 8.0,
            19.0,
        ),
        &folder.title,
        11.5,
        fonts::LABEL,
        colors().text,
        Align::Center,
    );
    let mut dropped = None;
    if let Some(at) = data.pins.iter().position(|pin| pin.path == *first) {
        response.dnd_set_drag_payload(PinDrag {
            pin: at,
            path: first.clone(),
            app: false,
        });
        dropped = drop_on(ui, &response, rect, at, Some(first));
    }
    (response.clicked(), dropped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_middle_of_a_tile_groups() {
        let tile = at(100.0, 100.0, 80.0, 80.0);
        let drop = |x, y| drop_at(tile, pos2(x, y), true);
        assert_eq!(drop(140.0, 140.0), Drop::Group);
        assert_eq!(drop(121.0, 159.0), Drop::Group);
        for (x, y) in [
            (119.0, 140.0),
            (161.0, 140.0),
            (140.0, 119.0),
            (140.0, 161.0),
        ] {
            assert_eq!(drop(x, y), Drop::Move, "{x} {y}");
        }
        assert_eq!(drop_at(tile, pos2(140.0, 140.0), false), Drop::Move);
    }
}
