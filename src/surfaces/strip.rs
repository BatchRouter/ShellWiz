//! The apps on the taskbar.
use super::*;
use crate::tasks::ops::Op;
use wheel::MiddleClick;
use wiz_ui::motion;

pub(super) struct BarApp<'a> {
    pub(super) key: String,
    pub(super) pin: Option<&'a Entry>,
    pub(super) windows: Vec<&'a Task>,
    /// The window of a button with a name, when each has its own.
    pub(super) only: Option<&'a Task>,
    /// The number that Super starts it with, while the numbers show.
    pub(super) number: Option<u8>,
}

impl BarApp<'_> {
    pub(super) fn label(&self) -> &str {
        self.pin
            .map(|pin| pin.label.as_str())
            .or_else(|| self.windows.first().map(|window| window.app.as_str()))
            .filter(|label| !label.is_empty())
            .unwrap_or("Application")
    }

    pub(super) fn click_action(&self, active: isize, center_x: f32, cycle: bool) -> Option<Action> {
        if let Some(window) = self.only {
            return Some(Action::Task(window.id));
        }
        if self.windows.len() > 1 && !cycle {
            return Some(Action::WindowGroup(self.key.clone(), center_x));
        }
        self.window_to_activate(active)
            .map(|window| Action::Task(window.id))
            .or_else(|| self.pin.map(|entry| Action::Launch(entry.clone())))
    }

    pub(super) fn window_to_activate(&self, active: isize) -> Option<&Task> {
        if let Some(index) = self.windows.iter().position(|window| window.id == active) {
            return self.windows.get((index + 1) % self.windows.len()).copied();
        }
        self.windows
            .iter()
            .find(|window| !window.minimized)
            .copied()
            .or_else(|| self.windows.first().copied())
    }
}

pub(super) fn bar_apps<'a>(data: &View<'a>) -> Vec<BarApp<'a>> {
    let mut groups: Vec<BarApp<'_>> = Vec::new();
    let pins = data.taskbar_pins.unwrap_or(data.pins);
    let limit = if data.taskbar_pins.is_some() {
        pins.len()
    } else {
        crate::model::DEFAULT_BAR_PINS
    };
    for pin in pins
        .iter()
        .filter(|entry| entry.kind == Kind::App)
        .take(limit)
    {
        let key = app_key(&pin.label);
        if groups.iter().all(|group| group.key != key) {
            groups.push(BarApp {
                key,
                pin: Some(pin),
                windows: Vec::new(),
                only: None,
                number: None,
            });
        }
    }
    for task in data.tasks {
        #[cfg(target_os = "linux")]
        if !crate::bars::shows(task.id) {
            continue;
        }
        let key = app_key(&task.app);
        let existing = if key.is_empty() || key == "application" {
            None
        } else {
            groups
                .iter()
                .position(|group| group.key == key)
                .or_else(|| {
                    groups.iter().position(|group| {
                        group
                            .pin
                            .filter(|pin| !filewiz_named(&pin.label))
                            .and_then(|pin| pin.path.file_stem()?.to_str())
                            .is_some_and(|stem| app_key(stem) == key)
                    })
                })
        };
        if let Some(index) = existing {
            groups[index].windows.push(task);
        } else {
            let key = if key.is_empty() || key == "application" {
                format!("window-{}", task.id)
            } else {
                key
            };
            groups.push(BarApp {
                key,
                pin: None,
                windows: vec![task],
                only: None,
                number: None,
            });
        }
    }
    if !data.appearance.show_pins {
        groups.retain(|group| !group.windows.is_empty());
    }
    groups
}

pub(super) fn app_key(label: &str) -> String {
    let key: String = label
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
    match key.as_str() {
        "chrome" => "googlechrome".into(),
        "code" => "visualstudiocode".into(),
        "msedge" | "edge" => "microsoftedge".into(),
        "calc" | "calculatorapp" => "calculator".into(),
        "explorer" => "fileexplorer".into(),
        "terminal" | "wt" => "windowsterminal".into(),
        "zipwizdesktop" => "zipwiz".into(),
        "filewizdesktop" | "shellwizfiles" => "filewiz".into(),
        _ => key,
    }
}

pub(super) fn bar_app(
    ui: &Ui,
    rect: Rect,
    app: &BarApp<'_>,
    data: &View<'_>,
    look: moves::Look,
    moves: &mut moves::Moves,
    hovered: &mut Option<(String, f32)>,
) -> Option<Action> {
    let window = app
        .only
        .or_else(|| {
            app.windows
                .iter()
                .find(|window| window.id == data.active)
                .copied()
        })
        .or_else(|| app.windows.first().copied());
    let label = app.label();
    let sense = if app.pin.is_some() {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let in_use = app.windows.iter().any(|window| window.id == data.active);
    let said = spoken(label, app.windows.len(), in_use);
    let response = match app.only {
        None => control_with_sense(ui, rect, ("app_group", &app.key), &said, sense),
        Some(window) => {
            let id = ("app_window", &app.key, window.id);
            control_with_sense(ui, rect, id, &window.title, sense)
        }
    };
    let pinned_step = app.pin.filter(|_| response.has_focus()).and_then(|_| {
        let arrows = if Dock::of(&data.appearance).vertical() {
            [Key::ArrowUp, Key::ArrowDown]
        } else {
            [Key::ArrowLeft, Key::ArrowRight]
        };
        ui.input_mut(|input| {
            let back = input.consume_key(Modifiers::CTRL, arrows[0]);
            let on = input.consume_key(Modifiers::CTRL, arrows[1]);
            (back || on).then_some(if back { -1 } else { 1 })
        })
    });
    if let Some(step) = pinned_step {
        let pins = bar_apps(data);
        let pins: Vec<_> = pins.iter().take_while(|app| app.pin.is_some()).collect();
        let from = pins.iter().position(|other| other.key == app.key);
        if let Some((from, to)) =
            from.and_then(|from| Some((from, neighbor(from, step, pins.len())?)))
        {
            return Some(drag::bar_move(from, to));
        }
    }
    if app.pin.is_some()
        && response.is_pointer_button_down_on()
        && let Some(origin) = ui.input(|input| {
            let primary = input.pointer.primary_down();
            input.pointer.press_origin().filter(|_| primary)
        })
    {
        moves.drag.press(&app.key, origin);
    }
    if !ui.is_rect_visible(rect) {
        return None;
    }
    let real = rect;
    let dock = Dock::of(&data.appearance);
    let rect = rect.translate(dock.way(look.shift));
    let mut painter = ui.painter().clone();
    painter.multiply_opacity(look.shown);
    let painter = &painter;
    let active = window.is_some_and(|window| window.id == data.active && !window.minimized);
    let shown = if active || look.lifted {
        1.0
    } else {
        hover(&response)
    };
    if look.lifted {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        // Nothing under it may show through.
        panel(painter, rect, 8.0, colors().bg, colors().line);
    }
    if shown > 0.0 {
        let fill = if active {
            colors().surface
        } else {
            colors().panel
        };
        panel(
            painter,
            rect,
            8.0,
            fill.gamma_multiply(shown),
            colors().line.gamma_multiply(shown),
        );
    }
    let badge = data
        .appearance
        .icon_counts
        // One of several buttons of an app is enough.
        .then(|| badges::shown().badge(&badges::ids(app)))
        .filter(|_| app.only.is_none_or(|only| app.windows[0].id == only.id))
        .unwrap_or_default();
    if badge.urgent {
        badges::paint_urgent(painter, rect);
    }
    focus_ring(painter, rect, &response);
    let icon = data.appearance.bar_size.measures().icon;
    let (center, named) = {
        // A column has no room for names.
        let named = app.only.is_some() && !dock.vertical();
        names::icon_place(rect, icon, named, dock.out())
    };
    let held = response.is_pointer_button_down_on();
    let press = motion::number(
        ui.ctx(),
        response.id.with("press"),
        if held { 0.88 } else { 1.0 },
        motion::Speed::Small,
    );
    let size = icon * press * (0.7 + 0.3 * look.shown);
    let mut lit = painter.clone();
    lit.multiply_opacity(look.light);
    if let Some(entry) = app.pin.filter(|entry| {
        filewiz_named(&entry.label)
            || product_named(&entry.label).is_some()
            || (data.appearance.sunset_icons && entry_id(entry, data).is_some())
            || data.app_icons.get(&entry.path).is_some_and(|pin| {
                let task = window.and_then(|task| data.icons.get(&task.id));
                pin.prefer_pin(task)
            })
    }) {
        entry_icon(&lit, center, size, entry, data);
    } else if let Some(window) = window {
        task_icon(&lit, center, size, window, data);
    } else if let Some(entry) = app.pin {
        entry_icon(&lit, center, size, entry, data);
    }
    if named && let Some(window) = window {
        names::name(&lit, rect, icon, &window.title);
    }
    if let Some(part) = badge.progress {
        badges::paint_progress(painter, rect, part, dock);
    } else if !app.windows.is_empty() {
        let multiple = app.only.is_none() && app.windows.len() > 1;
        running_indicator(painter, rect, response.id, active, multiple, dock);
    }
    if let Some(count) = badge.count {
        badges::paint_count(painter, square(center, icon), count);
    }
    if let Some(number) = app.number {
        names::badge(painter, square(center, icon), number);
    }
    let anchor = dock.along(real.intersect(ui.clip_rect()).center());
    let target = app.only.map(|window| (window.id, window.pid));
    if moves.drag.moving() {
        return None;
    }
    #[cfg(target_os = "linux")]
    if let Some(action) = drop_files::on(ui, rect, app, data) {
        return Some(action);
    }
    if data.appearance.scroll_windows && response.hovered() && !app.windows.is_empty() {
        let turned = ui.input(wheel::turned);
        // The row of apps must not scroll along.
        ui.input_mut(|input| input.smooth_scroll_delta = Vec2::ZERO);
        if turned != 0.0
            && let Some(step) = moves.wheel.turn(&app.key, turned, ui.input(|i| i.time))
        {
            let windows = app.windows.iter().map(|window| window.id).collect();
            let next = moves.wheel.window(windows, data.active, step);
            let task = next.and_then(|id| app.windows.iter().find(|task| task.id == id));
            if let Some(task) = task {
                return Some(Action::WindowOp(Op::Activate, task.id, task.pid));
            }
        }
    }
    if response.middle_clicked() {
        return middle_click(app, data);
    }
    if response.secondary_clicked() {
        return Some(Action::TaskMenu(app.key.clone(), anchor, target));
    }
    // One window is enough where there are buttons to show under it.
    let player = !app.windows.is_empty() && badges::shown().has_player(&badges::ids(app));
    if matches!(data.panel, Panel::Closed | Panel::Previews)
        && (app.windows.len() > 1 || player)
        && response.hovered()
        && !ui.input(|i| i.pointer.any_down())
    {
        *hovered = Some((app.key.clone(), anchor));
    }
    let alone = !player && (app.only.is_some() || app.windows.len() <= 1);
    let response = if data.panel == Panel::Closed && alone && !look.lifted {
        dock.tip(response, window.map_or(label, |task| task.title.as_str()))
    } else {
        response
    };
    if response.clicked() {
        let cycle = response.clicked_by(egui::PointerButton::Primary)
            && ui.input(|input| input.modifiers.ctrl);
        return app.click_action(data.active, anchor, cycle);
    }
    None
}

fn middle_click(app: &BarApp<'_>, data: &View<'_>) -> Option<Action> {
    match data.appearance.middle_click {
        MiddleClick::Open => app
            .pin
            .or_else(|| {
                data.apps
                    .iter()
                    .find(|entry| app_key(&entry.label) == app.key)
            })
            .map(|entry| Action::Launch(entry.clone())),
        MiddleClick::Close => app
            .only
            .as_ref()
            .or_else(|| app.windows.iter().find(|window| window.id == data.active))
            .or_else(|| app.windows.iter().find(|window| !window.minimized))
            .or_else(|| app.windows.first())
            // The same way as the close button of the previews.
            .map(|window| Action::WindowOp(Op::Close, window.id, window.pid)),
        MiddleClick::Nothing => None,
    }
}

fn running_indicator(
    painter: &Painter,
    rect: Rect,
    id: Id,
    active: bool,
    multiple: bool,
    dock: Dock,
) {
    let width = if active {
        17.0
    } else if multiple {
        9.0
    } else {
        6.0
    };
    let ctx = painter.ctx();
    let time = ctx.global_style().animation_time;
    let width = ctx.animate_value_with_time(id.with("running"), width, 1.5 * time);
    let color = if active {
        colors().accent
    } else {
        colors().muted
    };
    let middle = dock.along(rect.center());
    painter.rect_filled(dock.line(rect, middle, width, 1.0, 2.0), 1.0, color);
    if multiple {
        let dot = dock.line(rect, middle + width * 0.5 + 3.5, 2.0, 1.0, 2.0);
        painter.circle_filled(dot.center(), 1.0, colors().accent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::surfaces::tests::{launched, named, view};

    #[test]
    fn the_middle_button_opens_closes_or_does_nothing() {
        let apps = [named("Editor")];
        let tasks = [1, 2].map(|id| Task {
            id,
            pid: 1,
            title: "Text".to_owned(),
            app: "Editor".to_owned(),
            package: None,
            sunset_id: None,
            icon: None,
            minimized: false,
        });
        let press = |choice| {
            let appearance = Appearance {
                middle_click: choice,
                ..Appearance::default()
            };
            let data = view(&apps, &tasks, appearance);
            let group = &bar_apps(&data)[0];
            middle_click(group, &data)
        };
        assert_eq!(launched(press(MiddleClick::Open)), "Editor");
        let close = press(MiddleClick::Close);
        assert!(matches!(close, Some(Action::WindowOp(Op::Close, 2, 1))));
        assert!(press(MiddleClick::Nothing).is_none());
    }
}

/// The name of an app's button: how many windows it has, and whether one of
/// them is in use.
fn spoken(label: &str, windows: usize, in_use: bool) -> String {
    if windows == 0 {
        return label.to_owned();
    }
    let windows = crate::access::counted(windows, "window");
    let in_use = if in_use { ", in use" } else { "" };
    format!("{label}, {windows}{in_use}")
}

/// The place one step away, if there is one.
pub(super) fn neighbor(at: usize, step: isize, count: usize) -> Option<usize> {
    at.checked_add_signed(step).filter(|to| *to < count)
}

#[cfg(test)]
mod spoken_tests {
    use super::*;

    #[test]
    fn a_button_says_its_windows() {
        assert_eq!(spoken("Firefox", 0, false), "Firefox");
        assert_eq!(spoken("Firefox", 1, false), "Firefox, 1 window");
        assert_eq!(spoken("Firefox", 2, true), "Firefox, 2 windows, in use");
        assert_eq!(neighbor(0, -1, 3), None);
        assert_eq!(neighbor(1, 1, 3), Some(2));
        assert_eq!(neighbor(2, 1, 3), None);
    }
}
