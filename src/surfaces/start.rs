//! The Start menu: its frame, footer and notes.
use super::*;

mod folder;
pub(super) mod size;

impl Surfaces {
    pub fn menu(&mut self, ui: &mut Ui, data: &View<'_>) -> Option<Action> {
        let whole = ui.max_rect();
        let launcher = data.appearance.launcher == Launcher::Middle;
        let full = size::full(data.appearance);
        let compact = size::of(data.appearance) == StartSize::Compact;
        let surface = if full { size::column(whole) } else { whole };
        // What the larger buttons of a full screen push down.
        let lower = if full { 11.0 } else { 0.0 };
        let inset = match surface.width() {
            ..400.0 => 14.0,
            _ if launcher => 20.0,
            _ => 27.0,
        };
        let left = surface.left() + inset;
        let right = surface.right() - inset;
        // The field of the launcher is taller, and all else has the same steps.
        let top = surface.top() + if launcher { 4.0 } else { 0.0 };
        let footer_height = if launcher { 45.0 } else { 55.0 };
        let footer_top = surface.bottom() - footer_height;
        frame(ui.painter(), whole, surface, footer_top, full);
        let search = if launcher {
            let width = surface.width();
            at(surface.left(), surface.top(), width, LAUNCHER_FIELD)
        } else {
            at(left, top + 16.0 + lower / 2.75, right - left, 43.0 + lower)
        };
        let finished = self.begin_search(ui.ctx(), data);
        let keys = self.search(ui, data, search, launcher);
        let query_present = !self.query.trim().is_empty();
        // Actions take the place of all of it, under their own heading.
        let asking = self.work.asking();
        let folder = self.folder.is_some() && !query_present && !asking;
        if !query_present && !asking && !folder {
            self.scope = Scope::All;
            let (label, icon) = if self.all_apps {
                ("Back", Icon::Back)
            } else {
                ("All apps", Icon::List)
            };
            let high = size::hit(data.appearance, 28.0);
            let rect = at(right - 89.0, top + 77.0 + lower / 2.0, 89.0, high);
            if compact {
                self.all_apps = false;
            } else if labeled_control(ui, rect, "all_apps", label, icon, true).clicked() {
                self.all_apps = !self.all_apps;
                self.selected = None;
                self.focus_search = true;
                self.reset_scroll = true;
            }
            if !self.all_apps && data.pins.len() > 1 && right - left >= 350.0 {
                text(
                    ui.painter(),
                    pos2(rect.left() - 12.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    "Drag to move or group",
                    11.0,
                    fonts::REGULAR,
                    colors().muted,
                );
            }
        }
        let heading = if query_present {
            "Search results"
        } else if self.all_apps {
            "All apps"
        } else {
            "Pinned"
        };
        if query_present {
            let high = size::hit(data.appearance, 30.0);
            if self.scope.show(
                ui,
                at(left, top + 76.0 + lower / 2.0, right - left, high),
                data.file_search,
            ) {
                self.selected = None;
                self.focus_search = true;
                self.reset_scroll = true;
                ui.ctx().request_repaint();
            }
        } else if !asking && !folder {
            text(
                ui.painter(),
                pos2(left + 2.0, top + 91.0 + lower),
                Align2::LEFT_CENTER,
                heading,
                15.0,
                fonts::HEADING,
                colors().text,
            );
        }
        let found = self.found(ui.ctx(), data);
        // A folder that is down to one app is none any more.
        if found.open.is_none() && folder {
            self.folder = None;
            ui.ctx().request_repaint();
        }
        let frame = found.open.as_ref().map(|open| {
            let width = right - left;
            let frame = folder::frame(data.appearance, left, top, width, open.apps.len());
            let row = at(
                left,
                top + 77.0 + lower / 2.0,
                width,
                size::hit(data.appearance, 30.0),
            );
            self.folder_header(ui, row, frame, open);
            frame
        });
        let query = self.query.trim().to_owned();
        let query = query.as_str();
        let groups = search::results(
            data,
            self.all_apps,
            query,
            !keys.changed,
            self.scope,
            &found,
        );
        let searchable = self.all_apps || !query.is_empty() || found.only;
        let searching = !found.only
            && self.scope.includes(Scope::Files)
            && data.file_search
            && query.chars().count() >= 2
            && (data.searching || keys.changed);
        let count = groups.iter().map(|group| group.items.len()).sum::<usize>();
        if !query.is_empty() && !searching {
            let found = crate::access::counted(count, "result");
            crate::access::say(ui.ctx(), "results", &found);
        }
        let before = self.selected;
        self.selected = move_selection(before, count, keys.move_by, searchable);
        let item = |index| {
            let mut items = groups.iter().flat_map(|group| &group.items);
            items.nth(index).copied()
        };
        if before.is_none()
            && keys.move_by == 0
            && self
                .selected
                .and_then(item)
                .is_some_and(MenuItem::needs_a_choice)
        {
            self.selected = None;
        }
        let selected = self.selected;
        let mut action = selected
            .filter(|_| keys.launch || keys.pin)
            .and_then(item)
            .and_then(|item| item.action(keys.pin));
        let mut asked = entries::Asked::default();
        match selected.and_then(item) {
            Some(MenuItem::Extra(row)) if keys.launch => asked.row = Some(row.clone()),
            Some(item) if keys.actions && query_present => asked.show = item.about(),
            Some(MenuItem::Folder(folder)) if keys.launch => {
                asked.folder = Some(folder.apps[0].path.clone());
            }
            Some(MenuItem::Entry(entry))
                if keys.actions
                    && !self.all_apps
                    && data.pins.iter().any(|pin| pin.path == entry.path) =>
            {
                asked.show = Some(search::Shows::Pin(entry.clone()));
            }
            Some(MenuItem::Recent(recent)) if keys.actions => {
                asked.show = Some(search::Shows::Recent(recent.entry.clone()));
            }
            _ => {}
        }

        let mut body_bottom = footer_top - 9.0;
        if let Some(status) = data.status {
            body_bottom -= 36.0;
            let status_rect = at(left, body_bottom + 5.0, right - left, 30.0);
            panel(
                ui.painter(),
                status_rect,
                6.0,
                colors().surface,
                colors().warning,
            );
            icon(
                ui.painter(),
                pos2(left + 16.0, status_rect.center().y),
                16.0,
                Icon::Warning,
                colors().warning,
            );
            clipped_text(
                ui.painter(),
                at(
                    left + 31.0,
                    status_rect.top(),
                    status_rect.width() - 41.0,
                    30.0,
                ),
                status,
                12.0,
                fonts::REGULAR,
                colors().text,
                Align::Min,
            );
        }

        let body = Rect::from_min_max(pos2(left, top + 115.0 + lower), pos2(right, body_bottom));
        let mut content = 0.0;
        if body.height() > 0.0 {
            let reset_scroll = std::mem::take(&mut self.reset_scroll);
            let result = ui
                .scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(body));
                    ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                    ui.spacing_mut().scroll = egui::style::ScrollStyle::thin();
                    let mut scroll = egui::ScrollArea::vertical()
                        .id_salt("launcher_content")
                        .max_height(body.height())
                        .auto_shrink([false, false]);
                    if reset_scroll {
                        scroll = scroll.vertical_scroll_offset(0.0);
                    }
                    let shown = scroll.show(ui, |ui| {
                        let mut action = None;
                        let mut base_index = 0;
                        // The offers below do not mean that something was found.
                        let offers = !found.only && search::only_offers(&groups);
                        let nothing = groups.is_empty() || offers;
                        if nothing {
                            empty_results(ui, searching, query, self.scope);
                        }
                        for group in &groups {
                            if let Some(a) = draw_group(
                                ui,
                                group,
                                data,
                                selected.and_then(|at| at.checked_sub(base_index)),
                                keys.move_by != 0,
                                heading,
                                &mut asked,
                            ) {
                                action = Some(a);
                            }
                            base_index += group.items.len();
                        }
                        if searching && count > 0 && !nothing {
                            body_note(ui, "Searching indexed files…");
                        }
                        action
                    });
                    content = shown.content_size.y;
                    shown.inner
                })
                .inner;
            action = result.or(action);
        }
        if launcher {
            let around = body.top() - surface.top() + surface.bottom() - body_bottom;
            let height = (around + content).round().min(LAUNCHER_H);
            if height != self.launcher_height {
                self.launcher_height = height;
                ui.ctx().request_repaint();
            }
        }

        drop(groups);
        if let Some(frame) = frame {
            folder::taken_out(ui.ctx(), frame);
        }
        // Only what was chosen among the results is counted.
        if query_present && let Some(action) = &action {
            crate::learned::record(data.appearance.learn_from_use, &self.query, action);
        }
        if let Some(row) = asked.row {
            action = self.perform(ui.ctx(), data, row.does);
        } else if let Some(view) = asked.show {
            self.show_actions(ui.ctx(), view);
        }
        if let Some(app) = asked.folder {
            self.folder = Some(app);
            self.selected = None;
            self.focus_search = true;
            self.reset_scroll = true;
            ui.ctx().request_repaint();
        }
        let action = finished.or(action);
        let footer = if launcher {
            at(left, footer_top + 6.0, right - left, 34.0)
        } else {
            let high = size::hit(data.appearance, 34.0);
            at(left, footer_top + 27.0 - high / 2.0, right - left, high)
        };
        let action = footer_controls(ui, footer, data, launcher).or(action);
        // A click beside the content of a full screen closes it.
        let beside = |input: &egui::InputState| {
            let pointer = input
                .pointer
                .interact_pos()
                .filter(|_| input.pointer.primary_clicked());
            pointer.is_some_and(|at| whole.contains(at) && !surface.contains(at))
        };
        if full && action.is_none() && ui.input(beside) {
            return Some(Action::Dismiss);
        }
        if matches!(action, Some(Action::Pin(_))) {
            self.focus_search = true;
            ui.ctx().request_repaint();
        }
        action
    }
}

/// What the keys do, for those who never touch the mouse here.
fn key_hints(ui: &Ui, rect: Rect) {
    let mut x = rect.left();
    for (key, does) in [
        ("↑↓", "Choose"),
        ("Enter", "Open"),
        ("Ctrl+Enter", "Pin"),
        ("Esc", "Close"),
    ] {
        let font = |size, face| fonts::font(ui.ctx(), size, face);
        let painter = ui.painter();
        let line = |text: &str, size, face, color| {
            painter.layout_no_wrap(text.to_owned(), font(size, face), color)
        };
        let key = line(key, 11.0, fonts::LABEL, colors().text);
        let does = line(does, 11.5, fonts::REGULAR, colors().muted);
        let cap = at(x, rect.center().y - 10.0, key.size().x + 12.0, 20.0);
        let end = cap.right() + 6.0 + does.size().x;
        if end > rect.right() {
            return;
        }
        panel(painter, cap, 5.0, colors().surface, colors().line);
        painter.galley(cap.center() - key.size() * 0.5, key, colors().text);
        let place = pos2(cap.right() + 6.0, rect.center().y - does.size().y * 0.5);
        painter.galley(place, does, colors().muted);
        x = end + 16.0;
    }
}

fn person(painter: &Painter, rect: Rect, data: &View<'_>) {
    crate::sunset::paint(
        painter,
        square(rect.left_center() + vec2(13.0, 0.0), 25.0),
        "user-accounts",
    );
    let name = if data.session {
        "Separate desktop"
    } else {
        shellwiz::person()
    };
    text(
        painter,
        rect.left_center() + vec2(33.0, 0.0),
        Align2::LEFT_CENTER,
        name,
        12.5,
        fonts::LABEL,
        colors().text,
    );
}

fn footer_controls(ui: &Ui, rect: Rect, data: &View<'_>, launcher: bool) -> Option<Action> {
    if launcher {
        // The buttons at the other end need this much.
        key_hints(ui, rect.with_max_x(rect.right() - 190.0));
    } else {
        person(ui.painter(), rect, data);
    }
    let side = size::hit(data.appearance, 30.0);
    let exit = at(rect.right() - side, rect.top(), side, rect.height());
    // Without a taskbar underneath, signing out in the power menu is the way out.
    // A cross in the launcher would look like the one that closes a window.
    let closable = !crate::desktop::own_session() && (data.session || !launcher);
    let settings = if closable {
        at(exit.left() - side - 6.0, rect.top(), side, rect.height())
    } else {
        exit
    };
    let label = if data.session {
        "Leave separate desktop"
    } else {
        "Exit taskbar"
    };
    if closable && icon_control(ui, exit, "menu_exit", label, Icon::Close, colors().muted).clicked()
    {
        return Some(Action::Exit);
    }
    if icon_control(
        ui,
        settings,
        "menu_settings",
        "Settings",
        Icon::Settings,
        colors().muted,
    )
    .clicked()
    {
        return Some(Action::Settings);
    }
    #[cfg(not(windows))]
    if let Some(action) = crate::power_menu::button(
        ui,
        at(settings.left() - 92.0, rect.top(), 86.0, rect.height()),
    ) {
        return Some(action);
    }
    if cfg!(windows) && !data.session {
        let show_label = rect.width() >= 340.0 && !launcher;
        let width = if show_label { 153.0 } else { 30.0 };
        let session = at(
            settings.left() - width - 6.0,
            rect.top(),
            width,
            rect.height(),
        );
        let response = if show_label {
            labeled_control(
                ui,
                session,
                "session",
                "Separate desktop…",
                Icon::Application,
                false,
            )
            .on_hover_text("Open a separate desktop")
        } else {
            icon_control(
                ui,
                session,
                "session",
                "Open a separate desktop",
                Icon::Application,
                colors().muted,
            )
        };
        if response.clicked() {
            return Some(Action::Session);
        }
    }
    None
}

fn empty_results(ui: &mut Ui, searching: bool, query: &str, scope: Scope) {
    let (message, detail, symbol) = if query.is_empty() {
        (
            "No items to show",
            "Use search to find open windows and folders.",
            Icon::Grid,
        )
    } else if searching {
        ("Searching indexed files…", "", Icon::Search)
    } else if scope == Scope::Files && query.chars().count() < 2 {
        (
            "Type at least two characters",
            "Search files and folders by name.",
            Icon::Search,
        )
    } else if scope != Scope::All {
        (
            "No matches in this category",
            "Choose All to search everywhere.",
            Icon::Search,
        )
    } else {
        (
            "No matches",
            "Try another app, setting or folder name.",
            Icon::Search,
        )
    };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 128.0), Sense::hover());
    let center = rect.center().x;
    let painter = ui.painter();
    let chip = square(pos2(center, rect.top() + 33.0), 39.0);
    panel(painter, chip, RADIUS, colors().surface, colors().line);
    icon(painter, chip.center(), 21.0, symbol, colors().accent);
    text(
        painter,
        pos2(center, rect.top() + 72.0),
        Align2::CENTER_CENTER,
        message,
        15.0,
        fonts::HEADING,
        colors().text,
    );
    if !detail.is_empty() {
        clipped_text(
            painter,
            at(rect.left(), rect.top() + 86.0, rect.width(), 20.0),
            detail,
            12.0,
            fonts::REGULAR,
            colors().muted,
            Align::Center,
        );
    }
}

pub(super) fn body_note(ui: &mut Ui, label: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
    icon(
        ui.painter(),
        pos2(rect.left() + 8.0, rect.center().y),
        15.0,
        Icon::Search,
        colors().accent,
    );
    text(
        ui.painter(),
        rect.left_center() + vec2(21.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        12.0,
        fonts::REGULAR,
        colors().muted,
    );
}

/// The panel and the line above its footer. A full screen has no edge.
fn frame(painter: &Painter, whole: Rect, surface: Rect, footer_top: f32, full: bool) {
    let line = Stroke::new(1.0_f32, colors().line);
    if full {
        crate::depth::fill(painter, whole, 0.0, colors().panel);
        painter.hline(surface.x_range(), footer_top, line);
        return;
    }
    crate::depth::fill(painter, surface, 12.0, colors().panel);
    crate::depth::fill(
        painter,
        Rect::from_min_max(pos2(surface.left(), footer_top), surface.right_bottom()),
        egui::CornerRadius {
            nw: 0,
            ne: 0,
            sw: 12,
            se: 12,
        },
        colors().bg,
    );
    painter.rect_stroke(surface, 12.0, line, StrokeKind::Inside);
    painter.hline(surface.shrink(1.0).x_range(), footer_top, line);
}
