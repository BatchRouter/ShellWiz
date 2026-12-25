//! Rows and icons of apps, files and windows.
use super::*;
/// What was clicked that only the search itself can answer.
#[derive(Default)]
pub(super) struct Asked {
    pub(super) row: Option<search::Extra>,
    /// The app, file or folder whose actions were asked for.
    pub(super) actions_of: Option<Entry>,
}

pub(super) fn draw_group(
    ui: &mut Ui,
    group: &Group<'_>,
    data: &View<'_>,
    // Counted from the first row of this group.
    selected: Option<usize>,
    scroll: bool,
    fixed_heading: &str,
    asked: &mut Asked,
) -> Option<Action> {
    let width = ui.available_width() - 10.0;
    if group.label != fixed_heading {
        let (heading, _) = ui.allocate_exact_size(vec2(width, 28.0), Sense::hover());
        text(
            ui.painter(),
            pos2(heading.left() + 2.0, heading.top() + 10.0),
            Align2::LEFT_CENTER,
            group.label,
            14.0,
            fonts::HEADING,
            colors().text,
        );
    }
    if group.items.is_empty() {
        body_note(ui, "Open All apps to pin an app here.");
        ui.add_space(14.0);
        return None;
    }
    let (columns, height, gap) = match group.layout {
        GroupLayout::Tiles => (((width + 7.0) / 78.0).clamp(1.0, 6.0) as usize, 82.0, 7.0),
        GroupLayout::Places => (((width + 6.0) / 145.0).clamp(1.0, 3.0) as usize, 37.0, 6.0),
        GroupLayout::Rows => (1, 44.0, 4.0),
    };
    let item_width = (width - (columns - 1) as f32 * gap) / columns as f32;
    let mut action = None;
    let results = fixed_heading == search::RESULTS;
    for (row_index, row) in group.items.chunks(columns).enumerate() {
        let (row_rect, _) = ui.allocate_exact_size(vec2(width, height + gap), Sense::hover());
        for (column, item) in row.iter().enumerate() {
            let index = row_index * columns + column;
            let mut rect = at(
                row_rect.left() + column as f32 * (item_width + gap),
                row_rect.top(),
                item_width,
                height,
            );
            let marked = selected == Some(index);
            if marked && scroll {
                ui.scroll_to_rect(rect, None);
            }
            let opacity = ui.opacity();
            if results {
                let key = item.key(group.label);
                let place = rect;
                let top = rect.top() - ui.min_rect().top();
                let (now, shown) = search::glide(ui.ctx(), key, top);
                // It is clicked where it is seen.
                rect = rect.translate(vec2(0.0, now - top));
                ui.multiply_opacity(shown);
                if search::drawn(ui, key, rect, marked, scroll) {
                    ui.scroll_to_rect(place, None);
                }
            }
            let selected = marked;
            if results
                && let MenuItem::Entry(entry) = item
                && ui.rect_contains_pointer(rect)
                && ui.input(|input| input.pointer.secondary_clicked())
            {
                asked.actions_of = Some((*entry).clone());
            }
            if ui.is_rect_visible(rect) {
                let result = match item {
                    MenuItem::Entry(entry) => entry_button(
                        ui,
                        rect,
                        entry,
                        group,
                        data,
                        selected,
                        (group.layout == GroupLayout::Tiles && data.pins.len() > 1)
                            .then_some(index),
                    ),
                    MenuItem::Task(task) => window_button(ui, rect, task, data, selected),
                    MenuItem::Answer(answer) => answer_button(ui, rect, answer, selected),
                    MenuItem::Command(command) => {
                        let clicked =
                            named_button(ui, rect, command.icon, (command.title, ""), selected);
                        clicked.then(|| command.action.clone())
                    }
                    MenuItem::Page(page) => {
                        let clicked = named_button(
                            ui,
                            rect,
                            Icon::Settings,
                            (page.title, "Settings"),
                            selected,
                        );
                        clicked.then_some(Action::SettingsPage(page.id))
                    }
                    MenuItem::Choice(choice) => {
                        let place = choice.place;
                        let named = (place.title, choice.near);
                        ui.push_id((choice.page.id, place.card), |ui| {
                            named_button(ui, rect, Icon::Settings, named, selected)
                        })
                        .inner
                        .then_some(Action::SettingsOption(choice.page.id, place))
                    }
                    MenuItem::Extra(extra) => {
                        if search::extra_button(ui, rect, extra, selected) {
                            asked.row = Some((*extra).clone());
                        }
                        None
                    }
                };
                action = result.or(action);
            }
            ui.set_opacity(opacity);
        }
    }
    ui.add_space(14.0);
    action
}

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

fn entry_button(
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

pub(super) fn elide_path(path: &str, mut fits: impl FnMut(&str) -> bool) -> Cow<'_, str> {
    if fits(path) {
        return Cow::Borrowed(path);
    }
    let prefix = if matches!(
        path.as_bytes(),
        [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\' | b'/', ..]
    ) {
        &path[..3]
    } else if path.starts_with("\\\\") {
        "\\\\"
    } else {
        ""
    };
    let mut best = None;
    for (separator, _) in path.rmatch_indices(['\\', '/']) {
        let shortened = format!("{prefix}…{}", &path[separator..]);
        if !fits(&shortened) {
            break;
        }
        best = Some(shortened);
    }
    best.map_or(Cow::Borrowed(path), Cow::Owned)
}

fn answer_button(ui: &Ui, rect: Rect, answer: &str, selected: bool) -> Option<Action> {
    let response = control(ui, rect, ("answer", answer), &format!("Copy {answer}"));
    let painter = ui.painter();
    row_background(painter, rect, &response, selected, true);
    text(
        painter,
        pos2(rect.left() + 22.0, rect.center().y),
        Align2::CENTER_CENTER,
        "=",
        20.0,
        fonts::REGULAR,
        colors().accent,
    );
    clipped_text(
        painter,
        at(rect.left() + 43.0, rect.top(), rect.width() - 100.0, 44.0),
        answer,
        if answer.len() > 24 { 15.0 } else { 18.0 },
        fonts::HEADING,
        colors().text,
        Align::Min,
    );
    text(
        painter,
        pos2(rect.right() - 13.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "Copy",
        12.0,
        fonts::LABEL,
        colors().muted,
    );
    response.clicked().then(|| Action::Copy(answer.to_owned()))
}

/// A row with one of our icons, and what kind of thing it is on the right.
fn named_button(
    ui: &Ui,
    rect: Rect,
    mark: Icon,
    (title, kind): (&str, &str),
    selected: bool,
) -> bool {
    let response = control(ui, rect, ("named", title, kind), title);
    let painter = ui.painter();
    row_background(painter, rect, &response, selected, true);
    icon(
        painter,
        pos2(rect.left() + 22.0, rect.center().y),
        20.0,
        mark,
        colors().accent,
    );
    clipped_text(
        painter,
        at(rect.left() + 43.0, rect.top(), rect.width() - 125.0, 44.0),
        title,
        13.5,
        fonts::LABEL,
        colors().text,
        Align::Min,
    );
    text(
        painter,
        pos2(rect.right() - 13.0, rect.center().y),
        Align2::RIGHT_CENTER,
        kind,
        12.0,
        fonts::LABEL,
        colors().muted,
    );
    response.clicked()
}

fn window_button(
    ui: &Ui,
    rect: Rect,
    task: &Task,
    data: &View<'_>,
    selected: bool,
) -> Option<Action> {
    let response = control(ui, rect, ("window", task.id), &task.title);
    let painter = ui.painter();
    row_background(painter, rect, &response, selected, false);
    task_icon(
        painter,
        pos2(rect.left() + 22.0, rect.center().y),
        24.0,
        task,
        data,
    );
    clipped_text(
        painter,
        at(
            rect.left() + 43.0,
            rect.top() + 5.0,
            rect.width() - 70.0,
            17.0,
        ),
        &task.title,
        13.0,
        fonts::LABEL,
        colors().text,
        Align::Min,
    );
    let app = if task.app.is_empty() {
        "Window"
    } else {
        &task.app
    };
    let state = if task.minimized {
        format!("{app} · Minimized")
    } else {
        app.to_owned()
    };
    clipped_text(
        painter,
        at(
            rect.left() + 43.0,
            rect.top() + 23.0,
            rect.width() - 70.0,
            14.0,
        ),
        &state,
        10.5,
        fonts::REGULAR,
        colors().muted,
        Align::Min,
    );
    if task.id == data.active {
        painter.circle_filled(
            pos2(rect.right() - 13.0, rect.center().y),
            2.5,
            colors().accent,
        );
    } else if response.hovered() || selected {
        icon(
            painter,
            pos2(rect.right() - 13.0, rect.center().y),
            13.0,
            Icon::ChevronRight,
            colors().accent,
        );
    }
    response
        .on_hover_text(&task.title)
        .clicked()
        .then_some(Action::Task(task.id))
}

pub(super) fn row_background(
    painter: &Painter,
    rect: Rect,
    response: &Response,
    selected: bool,
    card: bool,
) {
    if selected || response.has_focus() {
        panel(painter, rect, 7.0, colors().active, colors().accent);
    } else if response.hovered() {
        panel(painter, rect, 7.0, colors().panel, colors().line);
    } else if card {
        panel(painter, rect, 7.0, colors().surface, colors().line);
    }
}

pub(super) fn entry_id(entry: &Entry, data: &View<'_>) -> Option<&'static str> {
    if entry.kind == Kind::App
        && let Some(id) = data.shortcut_ids.get(&entry.path)
    {
        return Some(id);
    }
    crate::sunset::entry_id(entry)
}

pub(super) fn entry_icon(
    painter: &Painter,
    center: Pos2,
    size: f32,
    entry: &Entry,
    data: &View<'_>,
) {
    let rect = square(center, size);
    if entry.kind == Kind::App && filewiz_named(&entry.label) {
        mark::paint(painter, rect, Product::FileWiz);
    } else if entry.kind == Kind::App
        && let Some(product) = product_named(&entry.label)
    {
        mark::paint(painter, rect, product);
    } else if !crate::sunset::paint_item(
        painter,
        rect,
        data.appearance.sunset_icons,
        entry.kind,
        || entry_id(entry, data),
        data.app_icons.get(&entry.path),
    ) {
        let (symbol, tint) = match entry.kind {
            Kind::App => (application_icon(&entry.label), colors().accent),
            Kind::Folder => (place_icon(&entry.label), colors().accent),
            Kind::File => (Icon::Document, colors().accent),
        };
        panel(painter, rect, 6.0, colors().bg, colors().line);
        icon(painter, center, size * 0.66, symbol, tint);
    }
}

pub(super) fn task_icon(painter: &Painter, center: Pos2, size: f32, task: &Task, data: &View<'_>) {
    let rect = square(center, size);
    if filewiz_named(&task.app) {
        mark::paint(painter, rect, Product::FileWiz);
    } else if let Some(product) = product_named(&task.app) {
        mark::paint(painter, rect, product);
    } else if !crate::sunset::paint_item(
        painter,
        rect,
        data.appearance.sunset_icons,
        Kind::App,
        || task.sunset_id,
        task.package
            .as_ref()
            .and_then(|path| data.app_icons.get(path))
            .or_else(|| data.icons.get(&task.id)),
    ) {
        icon(
            painter,
            center,
            size * 0.92,
            application_icon(&task.app),
            colors().accent,
        );
    }
}

pub(super) fn filewiz_named(label: &str) -> bool {
    [
        "FileWiz",
        "FileWiz Desktop",
        "filewiz-desktop",
        "shellwiz-files",
    ]
    .iter()
    .any(|name| label.eq_ignore_ascii_case(name))
}

pub(super) fn product_named(name: &str) -> Option<Product> {
    Product::ALL.into_iter().find(|product| {
        name.eq_ignore_ascii_case(product.name())
            || (product == &Product::ZipWiz && name.eq_ignore_ascii_case("zipwiz-desktop"))
    })
}

fn application_icon(name: &str) -> Icon {
    let name = name.to_ascii_lowercase();
    if name.contains("terminal") || name.contains("powershell") || name.contains("code") {
        Icon::Code
    } else if name.contains("find") || name.contains("search") {
        Icon::Search
    } else if name.contains("paint") {
        Icon::Image
    } else if name.contains("calculator") {
        Icon::Table
    } else if name.contains("explorer") || name.contains("files") {
        Icon::Folder
    } else if name.contains("notepad") || name.contains("editor") {
        Icon::Text
    } else if name.contains("settings") {
        Icon::Settings
    } else if ["browser", "chrome", "edge", "firefox", "brave"]
        .iter()
        .any(|hint| name.contains(hint))
    {
        Icon::Network
    } else {
        Icon::Application
    }
}

fn place_icon(name: &str) -> Icon {
    let name = name.to_ascii_lowercase();
    if name.contains("download") {
        Icon::Extract
    } else if name.contains("document") {
        Icon::Document
    } else if name.contains("picture") {
        Icon::Image
    } else if name.contains("music") {
        Icon::Audio
    } else if name.contains("video") {
        Icon::Video
    } else if name.contains("desktop") {
        Icon::Application
    } else {
        Icon::Folder
    }
}
