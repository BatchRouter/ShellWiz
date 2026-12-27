//! Rows and icons of apps, files and windows.
use super::pins::{Held, entry_button, folder_button, recent_button};
use super::*;
/// What was clicked that only the search itself can answer.
#[derive(Default)]
pub(super) struct Asked {
    pub(super) row: Option<search::Extra>,
    /// What the actions were asked of.
    pub(super) show: Option<search::Shows>,
    /// An app of the folder that is to be opened.
    pub(super) folder: Option<std::path::PathBuf>,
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
        GroupLayout::Tiles => {
            let (columns, height) = size::tiles(data.appearance, width);
            (columns, height, 7.0)
        }
        GroupLayout::Places => {
            let columns = ((width + 6.0) / 145.0).clamp(1.0, 3.0) as usize;
            (columns, size::hit(data.appearance, 37.0), 6.0)
        }
        GroupLayout::List => (1, size::hit(data.appearance, 36.0), 0.0),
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
                && item.about().is_some()
                && ui.rect_contains_pointer(rect)
                && ui.input(|input| input.pointer.secondary_clicked())
            {
                asked.show = item.about();
            }
            let pinned = group.label == "Pinned" || group.label == search::IN_FOLDER;
            if pinned
                && let MenuItem::Entry(entry) = item
                && ui.rect_contains_pointer(rect)
                && ui.input(|input| input.pointer.secondary_clicked())
            {
                asked.show = Some(search::Shows::Pin((*entry).clone()));
            }
            if ui.is_rect_visible(rect) {
                let result = match item {
                    MenuItem::Recent(recent) => {
                        let (clicked, more) = recent_button(ui, rect, recent, data, selected);
                        if more {
                            asked.show = Some(search::Shows::Recent(recent.entry.clone()));
                        }
                        clicked.then(|| Action::Launch(recent.entry.clone()))
                    }
                    MenuItem::Entry(entry) => {
                        let at = || data.pins.iter().position(|pin| pin.path == entry.path);
                        let held = match group.label {
                            _ if data.pins.len() < 2 => None,
                            "Pinned" => at().map(Held::Grid),
                            search::IN_FOLDER => at().map(Held::InFolder),
                            _ => None,
                        };
                        let held = held.unwrap_or(Held::No);
                        entry_button(ui, rect, entry, group, data, selected, held)
                    }
                    MenuItem::Folder(folder) => {
                        let (clicked, moved) = folder_button(ui, rect, folder, data, selected);
                        if clicked {
                            asked.folder = Some(folder.apps[0].path.clone());
                        }
                        moved
                    }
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
    row_background(painter, rect, &response, selected, false);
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
    row_background(painter, rect, &response, selected, false);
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
        panel(painter, rect, 7.0, colors().hover, colors().hover);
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
        "filewiz-view",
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
